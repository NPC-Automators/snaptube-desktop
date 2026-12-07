//! GVS POT rules (§2.5B), ported from the GVS block of
//! `YouTubeExtractor.finishAttempt` and its `isPostLiveDvr` /
//! `appendPot` helpers in the Kotlin `YouTubeExtractor.kt`.
//!
//! When a client requires a GVS token and a provider is present, the
//! minted token is appended as a `pot=` query parameter to every media
//! URL. A provider returning `Ok(None)` is a token-less success; a
//! provider failure PROPAGATES and fails the client attempt.

use serde_json::Value;

use crate::clients::YouTubeClientConfig;
use crate::error::{codes, ExtractError, ExtractionException};
use crate::model::{ExtractedMediaInfo, FormatOption};
use crate::player_pot::PoTokenProvider;

/// Post-live-DVR gate for the GVS pot append (§2.5B, K6-3): the
/// original `Parser.addPoToken` exclusion is `isPostLiveDvr` ONLY —
/// `isLive` / `isLiveContent` do not exclude a format from the pot
/// append. Reads the raw player response's `videoDetails` (the parsed
/// [`ExtractedMediaInfo`] has no live field). True only when
/// `videoDetails.isPostLiveDvr` is exactly `true`.
pub fn is_post_live_dvr(response: &Value) -> bool {
    response
        .get("videoDetails")
        .and_then(|details| details.get("isPostLiveDvr"))
        .and_then(Value::as_bool)
        == Some(true)
}

/// Append `pot=<token>` to one URL (the Kotlin `withPot` helper): a
/// null or blank URL, and a URL that already carries a `pot=`
/// parameter, are returned unchanged; otherwise the parameter is
/// appended with `?` when the URL has no query string yet, `&` when it
/// has one.
pub fn append_pot_to_url(url: Option<&str>, token: &str) -> Option<String> {
    let url = url?;
    if url.trim().is_empty() || url.contains("pot=") {
        return Some(url.to_string());
    }
    let separator = if url.contains('?') { "&" } else { "?" };
    Some(format!("{url}{separator}pot={token}"))
}

/// Append `pot=<token>` to every media URL in `info`: the
/// `download_url` and `play_url` of every format in all three format
/// lists (`quick_music_formats`, `quick_video_formats`, `all_formats`),
/// plus `direct_play_url` and `direct_audio_url`. Subtitle URLs are
/// not carried in the desktop model, so subtitle pot append is skipped
/// (the K1 desktop note in the Kotlin source).
pub fn append_pot(info: &ExtractedMediaInfo, token: &str) -> ExtractedMediaInfo {
    fn pot_format(format: &FormatOption, token: &str) -> FormatOption {
        FormatOption {
            download_url: append_pot_to_url(format.download_url.as_deref(), token),
            play_url: append_pot_to_url(format.play_url.as_deref(), token),
            ..format.clone()
        }
    }
    ExtractedMediaInfo {
        quick_music_formats: info
            .quick_music_formats
            .iter()
            .map(|format| pot_format(format, token))
            .collect(),
        quick_video_formats: info
            .quick_video_formats
            .iter()
            .map(|format| pot_format(format, token))
            .collect(),
        all_formats: info
            .all_formats
            .iter()
            .map(|format| pot_format(format, token))
            .collect(),
        direct_play_url: append_pot_to_url(info.direct_play_url.as_deref(), token),
        direct_audio_url: append_pot_to_url(info.direct_audio_url.as_deref(), token),
        ..info.clone()
    }
}

/// The GVS POT leg of `finishAttempt` (§2.5B): append `pot=` to every
/// format URL when the client requires it and a provider is present;
/// the provider returning `Ok(None)` is a token-less success, as is a
/// blank token. Post-live-DVR streams are the ONLY exclusion in the
/// original (K6-3, re-audit of the original `Parser.addPoToken` gate:
/// the exclusion is `isPostLiveDvr` ONLY) — plain live streams
/// (`isLive` / `isLiveContent`) DO get `pot=` appended.
///
/// A [`crate::po_token::PoTokenException`] from the provider PROPAGATES
/// and fails this client attempt (§2.5B: it is a checked exception on
/// the original's `addPoToken`) — it is not swallowed into a token-less
/// success. In the original `PoTokenException` IS an `ExtractException`
/// with code 24; here it is a plain error type, so it is rethrown as
/// the equivalent code-24 [`ExtractionException`].
pub async fn apply_gvs_pot<P: PoTokenProvider + ?Sized>(
    provider: Option<&P>,
    config: YouTubeClientConfig,
    response: &Value,
    info: ExtractedMediaInfo,
    video_id: &str,
) -> Result<ExtractedMediaInfo, ExtractionException> {
    if !config.spec().gvs_pot_required || is_post_live_dvr(response) {
        return Ok(info);
    }
    let Some(provider) = provider else {
        return Ok(info);
    };
    let gvs = provider.gvs_po_token(config, video_id).await.map_err(|e| {
        ExtractionException::new(
            ExtractError::Other,
            codes::ERR_POTOKEN_EXTRACT_FAIL,
            format!("gvs pot failed for {}: {e}", config.spec().client_name),
        )
    })?;
    match gvs {
        Some(result) if !result.token.trim().is_empty() => Ok(append_pot(&info, &result.token)),
        _ => Ok(info),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;

    use super::*;
    use crate::model::{MediaKind, SubtitleOption};
    use crate::player_pot::{GvsPotFuture, PlayerPotFuture, PoTokenResult};
    use crate::po_token::PoTokenException;

    /// Fake GVS provider: counts mints and replays a scripted outcome.
    struct FakeGvsProvider {
        gvs_mints: AtomicUsize,
        outcome: FakeOutcome,
    }

    #[derive(Clone, Copy)]
    enum FakeOutcome {
        Token(&'static str),
        Tokenless,
        Fail,
    }

    impl FakeGvsProvider {
        fn new(outcome: FakeOutcome) -> Self {
            FakeGvsProvider {
                gvs_mints: AtomicUsize::new(0),
                outcome,
            }
        }
    }

    impl PoTokenProvider for FakeGvsProvider {
        fn player_po_token<'a>(
            &'a self,
            _config: YouTubeClientConfig,
            _visitor_data: &'a str,
        ) -> PlayerPotFuture<'a> {
            Box::pin(async { Ok(None) })
        }

        fn gvs_po_token<'a>(
            &'a self,
            _config: YouTubeClientConfig,
            _video_id: &'a str,
        ) -> GvsPotFuture<'a> {
            Box::pin(async move {
                self.gvs_mints.fetch_add(1, Ordering::SeqCst);
                match self.outcome {
                    FakeOutcome::Token(token) => Ok(Some(PoTokenResult {
                        token: token.to_string(),
                        visitor_data: None,
                    })),
                    FakeOutcome::Tokenless => Ok(None),
                    FakeOutcome::Fail => Err(PoTokenException {
                        fail_code: "mint_fail".to_string(),
                        detail: Some("fake".to_string()),
                    }),
                }
            })
        }
    }

    fn format_with_urls(download_url: Option<&str>, play_url: Option<&str>) -> FormatOption {
        FormatOption {
            download_url: download_url.map(str::to_string),
            play_url: play_url.map(str::to_string),
            ..FormatOption::new("18", "360p", MediaKind::Video, "mp4")
        }
    }

    fn info_fixture() -> ExtractedMediaInfo {
        ExtractedMediaInfo {
            quick_music_formats: vec![format_with_urls(
                Some("https://media.example/music"),
                None,
            )],
            quick_video_formats: vec![format_with_urls(
                Some("https://media.example/quick?x=1"),
                Some("https://media.example/quick-play"),
            )],
            all_formats: vec![
                format_with_urls(
                    Some("https://media.example/full"),
                    Some("https://media.example/full-play?y=2"),
                ),
                format_with_urls(None, Some("")),
            ],
            subtitles: vec![SubtitleOption::new("en", "English")],
            direct_play_url: Some("https://media.example/direct".to_string()),
            direct_audio_url: Some("https://media.example/direct-audio?z=3".to_string()),
            ..ExtractedMediaInfo::new("https://example.com/watch", "Title")
        }
    }

    #[test]
    fn append_pot_to_url_cases() {
        // No query string yet: `?pot=`.
        assert_eq!(
            Some("https://x/v?pot=tok".to_string()),
            append_pot_to_url(Some("https://x/v"), "tok")
        );
        // Existing query string: `&pot=`.
        assert_eq!(
            Some("https://x/v?a=1&pot=tok".to_string()),
            append_pot_to_url(Some("https://x/v?a=1"), "tok")
        );
        // Already carrying a pot parameter: unchanged.
        assert_eq!(
            Some("https://x/v?pot=old".to_string()),
            append_pot_to_url(Some("https://x/v?pot=old"), "tok")
        );
        assert_eq!(
            Some("https://x/v?a=1&pot=old".to_string()),
            append_pot_to_url(Some("https://x/v?a=1&pot=old"), "tok")
        );
        // Blank and null URLs: unchanged.
        assert_eq!(Some(String::new()), append_pot_to_url(Some(""), "tok"));
        assert_eq!(
            Some("   ".to_string()),
            append_pot_to_url(Some("   "), "tok")
        );
        assert_eq!(None, append_pot_to_url(None, "tok"));
    }

    #[test]
    fn append_pot_covers_all_lists_and_direct_urls_only() {
        let info = info_fixture();
        let out = append_pot(&info, "tok");

        assert_eq!(
            Some("https://media.example/music?pot=tok".to_string()),
            out.quick_music_formats[0].download_url
        );
        assert_eq!(None, out.quick_music_formats[0].play_url);
        assert_eq!(
            Some("https://media.example/quick?x=1&pot=tok".to_string()),
            out.quick_video_formats[0].download_url
        );
        assert_eq!(
            Some("https://media.example/quick-play?pot=tok".to_string()),
            out.quick_video_formats[0].play_url
        );
        assert_eq!(
            Some("https://media.example/full?pot=tok".to_string()),
            out.all_formats[0].download_url
        );
        assert_eq!(
            Some("https://media.example/full-play?y=2&pot=tok".to_string()),
            out.all_formats[0].play_url
        );
        // Null / blank URLs stay as they were.
        assert_eq!(None, out.all_formats[1].download_url);
        assert_eq!(Some(String::new()), out.all_formats[1].play_url);
        assert_eq!(
            Some("https://media.example/direct?pot=tok".to_string()),
            out.direct_play_url
        );
        assert_eq!(
            Some("https://media.example/direct-audio?z=3&pot=tok".to_string()),
            out.direct_audio_url
        );
        // Subtitles are not touched, and neither is anything else.
        assert_eq!(info.subtitles, out.subtitles);
        assert_eq!(info.title, out.title);
        assert_eq!(info.url, out.url);
    }

    #[test]
    fn is_post_live_dvr_reads_video_details_flag() {
        assert!(is_post_live_dvr(
            &json!({"videoDetails": {"isPostLiveDvr": true}})
        ));
        assert!(!is_post_live_dvr(
            &json!({"videoDetails": {"isPostLiveDvr": false}})
        ));
        assert!(!is_post_live_dvr(&json!({"videoDetails": {}})));
        assert!(!is_post_live_dvr(&json!({})));
        // A non-boolean flag value is not `true`.
        assert!(!is_post_live_dvr(
            &json!({"videoDetails": {"isPostLiveDvr": "true"}})
        ));
    }

    #[tokio::test]
    async fn apply_gvs_pot_not_required_leaves_info_unchanged() {
        // WEB_EMBEDDED does not require a GVS token.
        let provider = FakeGvsProvider::new(FakeOutcome::Token("tok"));
        let info = info_fixture();
        let out = apply_gvs_pot(
            Some(&provider),
            YouTubeClientConfig::WebEmbedded,
            &json!({}),
            info.clone(),
            "vid",
        )
        .await
        .expect("no failure");
        assert_eq!(info, out);
        assert_eq!(0, provider.gvs_mints.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn apply_gvs_pot_no_provider_leaves_info_unchanged() {
        let info = info_fixture();
        let out = apply_gvs_pot::<FakeGvsProvider>(
            None,
            YouTubeClientConfig::Mweb,
            &json!({}),
            info.clone(),
            "vid",
        )
        .await
        .expect("no failure");
        assert_eq!(info, out);
    }

    #[tokio::test]
    async fn apply_gvs_pot_post_live_dvr_leaves_info_unchanged() {
        let provider = FakeGvsProvider::new(FakeOutcome::Token("tok"));
        let info = info_fixture();
        let out = apply_gvs_pot(
            Some(&provider),
            YouTubeClientConfig::Mweb,
            &json!({"videoDetails": {"isPostLiveDvr": true}}),
            info.clone(),
            "vid",
        )
        .await
        .expect("no failure");
        assert_eq!(info, out);
        assert_eq!(0, provider.gvs_mints.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn apply_gvs_pot_appends_token_to_all_urls() {
        let provider = FakeGvsProvider::new(FakeOutcome::Token("tok"));
        let out = apply_gvs_pot(
            Some(&provider),
            YouTubeClientConfig::Mweb,
            &json!({}),
            info_fixture(),
            "vid",
        )
        .await
        .expect("no failure");
        assert_eq!(1, provider.gvs_mints.load(Ordering::SeqCst));
        assert_eq!(
            Some("https://media.example/full?pot=tok".to_string()),
            out.all_formats[0].download_url
        );
        assert_eq!(
            Some("https://media.example/direct?pot=tok".to_string()),
            out.direct_play_url
        );
        assert_eq!(
            Some("https://media.example/music?pot=tok".to_string()),
            out.quick_music_formats[0].download_url
        );
    }

    #[tokio::test]
    async fn apply_gvs_pot_tokenless_and_blank_token_leave_info_unchanged() {
        let info = info_fixture();

        let provider = FakeGvsProvider::new(FakeOutcome::Tokenless);
        let out = apply_gvs_pot(
            Some(&provider),
            YouTubeClientConfig::Mweb,
            &json!({}),
            info.clone(),
            "vid",
        )
        .await
        .expect("token-less success");
        assert_eq!(info, out);
        assert_eq!(1, provider.gvs_mints.load(Ordering::SeqCst));

        let provider = FakeGvsProvider::new(FakeOutcome::Token("  "));
        let out = apply_gvs_pot(
            Some(&provider),
            YouTubeClientConfig::Mweb,
            &json!({}),
            info.clone(),
            "vid",
        )
        .await
        .expect("blank token is a no-op");
        assert_eq!(info, out);
    }

    #[tokio::test]
    async fn apply_gvs_pot_provider_error_propagates_as_code_24() {
        let provider = FakeGvsProvider::new(FakeOutcome::Fail);
        let err = apply_gvs_pot(
            Some(&provider),
            YouTubeClientConfig::Mweb,
            &json!({}),
            info_fixture(),
            "vid",
        )
        .await
        .expect_err("provider failure must propagate");
        assert_eq!(ExtractError::Other, err.error);
        assert_eq!(codes::ERR_POTOKEN_EXTRACT_FAIL, err.code);
        assert_eq!(24, err.code);
        assert_eq!("gvs pot failed for MWEB: mint_fail: fake", err.message);
    }
}
