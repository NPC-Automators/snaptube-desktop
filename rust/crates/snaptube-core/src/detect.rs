//! URL platform detection, input classification and URL normalisation.
//!
//! Ported from the Kotlin originals:
//! - `SiteCatalog.detectPlatform` / `SiteCatalog.isAdBlockedUrl`
//!   (`data/SiteCatalog.kt`) — platform-by-domain matching and the
//!   ad/tracker host blocklist used by the More-sites hub.
//! - `FormatUtils.looksLikeMediaUrl` / `FormatUtils.normalizeUrl`
//!   (`util/FormatUtils.kt`), as exercised by `DownloadTabScreen.kt`:
//!   a pasted/typed input that looks like a media URL is treated as a
//!   download URL, everything else is treated as a search query.
//!
//! Unlike the Kotlin substring matching, host matching here is
//! suffix-aware: `notyoutube.com` does not match YouTube, while
//! `music.youtube.com` and `m.youtube.com` do.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{CoreError, CoreResult};
use crate::site::Platform;

/// What the user's raw input (search box, clipboard, deep link) means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputKind {
    /// A (normalised) URL to extract / download.
    Url(String),
    /// Free-text search terms.
    Search(String),
}

/// Ad / tracker hosts blocked by the Snaptube shield.
///
/// Exact port of `adTrackerDomains` in `SiteCatalog.kt`.
const AD_TRACKER_HOSTS: &[&str] = &[
    "101com.com",
    "101order.com",
    "2mdn.net",
    "2o7.net",
    "360yield.com",
    "adnxs.com",
    "adservice.google.com",
    "ads.yahoo.com",
    "applovin.com",
    "criteo.com",
    "doubleclick.net",
    "googleadservices.com",
    "googlesyndication.com",
    "inmobi.com",
    "mbridge.com",
    "moatads.com",
    "outbrain.com",
    "pangleglobal.com",
    "pubnative.net",
    "scorecardresearch.com",
    "taboola.com",
    "vungle.com",
];

/// Explicit host aliases per platform. This is the primary detection
/// table; [`Platform::host_hints`] is consulted afterwards as a fallback
/// so hints added to `site.rs` are honoured too.
const PLATFORM_HOSTS: &[(Platform, &[&str])] = &[
    (
        Platform::YouTube,
        &["youtube.com", "youtu.be", "youtube-nocookie.com"],
    ),
    (Platform::Instagram, &["instagram.com", "instagr.am"]),
    (Platform::Facebook, &["facebook.com", "fb.watch", "fb.com"]),
    (Platform::Twitter, &["twitter.com", "x.com"]),
    (Platform::TikTok, &["tiktok.com"]),
    (Platform::Vimeo, &["vimeo.com"]),
    (Platform::Dailymotion, &["dailymotion.com", "dai.ly"]),
    (Platform::SoundCloud, &["soundcloud.com"]),
    (Platform::Twitch, &["twitch.tv"]),
    (Platform::Reddit, &["reddit.com", "redd.it"]),
    (Platform::Bilibili, &["bilibili.com", "b23.tv"]),
    (Platform::Pinterest, &["pinterest.com", "pin.it"]),
    (Platform::Snapchat, &["snapchat.com"]),
    (Platform::LinkedIn, &["linkedin.com", "lnkd.in"]),
    (Platform::Tumblr, &["tumblr.com"]),
    (Platform::Mixcloud, &["mixcloud.com"]),
    (Platform::Bandcamp, &["bandcamp.com"]),
    (Platform::OkRu, &["ok.ru"]),
    (Platform::Rumble, &["rumble.com"]),
    (Platform::SnackVideo, &["snackvideo.com"]),
    (Platform::Audiomack, &["audiomack.com"]),
    (Platform::Kick, &["kick.com"]),
];

/// Every non-`Generic` platform, for the `host_hints` fallback scan.
const ALL_PLATFORMS: &[Platform] = &[
    Platform::YouTube,
    Platform::Instagram,
    Platform::Facebook,
    Platform::Twitter,
    Platform::TikTok,
    Platform::Vimeo,
    Platform::Dailymotion,
    Platform::SoundCloud,
    Platform::Twitch,
    Platform::Reddit,
    Platform::Bilibili,
    Platform::Pinterest,
    Platform::Snapchat,
    Platform::LinkedIn,
    Platform::Tumblr,
    Platform::Mixcloud,
    Platform::Bandcamp,
    Platform::OkRu,
    Platform::Rumble,
    Platform::SnackVideo,
    Platform::Audiomack,
    Platform::Kick,
];

/// `true` when `host` equals `hint` or is a subdomain of it.
fn host_matches(host: &str, hint: &str) -> bool {
    let hint = hint.trim().trim_start_matches('.').to_ascii_lowercase();
    host == hint
        || host
            .strip_suffix(hint.as_str())
            .is_some_and(|prefix| prefix.ends_with('.'))
}

/// Extract the lower-cased host from a URL, accepting bare
/// (`youtube.com/watch?v=…`) as well as fully-qualified input.
/// Returns `None` when no plausible host can be found.
fn extract_host(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    Url::parse(&candidate)
        .ok()?
        .host_str()
        .map(|h| h.to_ascii_lowercase())
}

/// `true` when `host` looks like a real domain name: dot-separated
/// alphanumeric/hyphen labels with an alphabetic TLD of length >= 2.
fn looks_like_domain(host: &str) -> bool {
    if host.is_empty() || !host.contains('.') {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    labels.iter().all(|label| {
        !label.is_empty()
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    }) && labels
        .last()
        .is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Detect the platform a URL belongs to.
///
/// Mirrors `SiteCatalog.detectPlatform`: known catalog domains map to
/// their platform (including the Kotlin special cases `youtu.be` for
/// YouTube, `twitter.com` for Twitter/X and `fb.watch` for Facebook);
/// anything else is [`Platform::Generic`].
pub fn detect_platform(url: &str) -> Platform {
    let Some(host) = extract_host(url) else {
        return Platform::Generic;
    };
    for (platform, hosts) in PLATFORM_HOSTS {
        if hosts.iter().any(|hint| host_matches(&host, hint)) {
            return platform.clone();
        }
    }
    for platform in ALL_PLATFORMS {
        if platform
            .host_hints()
            .iter()
            .any(|hint| host_matches(&host, hint))
        {
            return platform.clone();
        }
    }
    Platform::Generic
}

/// Whether `url` is an ad/tracker URL blocked by the Snaptube shield.
///
/// Port of `SiteCatalog.isAdBlockedUrl`: the (sub)host must equal or be
/// a subdomain of a blocklisted host. Unparseable input is not blocked.
pub fn is_ad_or_tracker_url(url: &str) -> bool {
    let Some(host) = extract_host(url) else {
        return false;
    };
    AD_TRACKER_HOSTS
        .iter()
        .any(|tracker| host_matches(&host, tracker))
}

/// Whether `input` can be handed to the extractor as a URL.
///
/// Generalises `FormatUtils.looksLikeMediaUrl`: any `http(s)://` URL,
/// plus bare domains of known platforms (and any other plausible bare
/// domain), count as supported. Ad/tracker URLs, non-http(s) schemes,
/// blank input and free text with whitespace never count.
pub fn is_supported_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    if is_ad_or_tracker_url(trimmed) {
        return false;
    }
    if let Some((scheme, _)) = trimmed.split_once("://") {
        // Explicit scheme: only http/https are supported.
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return false;
        }
        return extract_host(trimmed).is_some_and(|h| looks_like_domain(&h));
    }
    // Bare input: must start with a plausible domain.
    let host_part = trimmed.split(['/', '?', '#']).next().unwrap_or("");
    // Strip an optional `:port` and any `user@` prefix before checking.
    let host_part = host_part.rsplit('@').next().unwrap_or(host_part);
    let host_part = host_part.split(':').next().unwrap_or(host_part);
    looks_like_domain(&host_part.to_ascii_lowercase())
}

/// Classify raw user input as a URL or as search terms.
///
/// Port of the `DownloadTabScreen` submit logic: input that looks like
/// a media URL becomes [`InputKind::Url`] (normalised), everything else
/// becomes [`InputKind::Search`] with the trimmed text.
pub fn classify_input(input: &str) -> InputKind {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return InputKind::Search(String::new());
    }
    if is_supported_url(trimmed) {
        match normalize_url(trimmed) {
            Ok(normalized) => return InputKind::Url(normalized),
            Err(_) => return InputKind::Search(trimmed.to_string()),
        }
    }
    InputKind::Search(trimmed.to_string())
}

/// Query parameters stripped by [`normalize_url`]: every `utm_*`
/// parameter plus the well-known click ids named in the contract.
fn is_tracking_param(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.starts_with("utm_") || key == "fbclid" || key == "si"
}

/// Normalise a URL: trim, add `https://` when no scheme is present and
/// strip tracking parameters (`utm_*`, `fbclid`, `si`).
///
/// Extends `FormatUtils.normalizeUrl` (which only added the scheme).
///
/// # Errors
/// [`CoreError::InvalidUrl`] for blank input, input containing
/// whitespace, a non-http(s) scheme, or input the URL parser rejects
/// / that has no host.
pub fn normalize_url(url: &str) -> CoreResult<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidUrl("empty URL".to_string()));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(CoreError::InvalidUrl(trimmed.to_string()));
    }
    let with_scheme = if let Some((scheme, _)) = trimmed.split_once("://") {
        let scheme_lower = scheme.to_ascii_lowercase();
        if scheme_lower != "http" && scheme_lower != "https" {
            return Err(CoreError::InvalidUrl(trimmed.to_string()));
        }
        trimmed.to_string()
    } else if trimmed.contains("://") {
        return Err(CoreError::InvalidUrl(trimmed.to_string()));
    } else {
        format!("https://{trimmed}")
    };

    let mut parsed =
        Url::parse(&with_scheme).map_err(|_| CoreError::InvalidUrl(trimmed.to_string()))?;
    match parsed.host_str() {
        Some(host) if looks_like_domain(&host.to_ascii_lowercase()) => {}
        _ => return Err(CoreError::InvalidUrl(trimmed.to_string())),
    }

    // Strip tracking parameters, preserving everything else in order.
    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| !is_tracking_param(key))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if parsed.query().is_some() {
        if kept.is_empty() {
            parsed.set_query(None);
        } else {
            let mut serializer = parsed.query_pairs_mut();
            serializer.clear();
            for (key, value) in &kept {
                serializer.append_pair(key, value);
            }
        }
    }
    Ok(parsed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_major_platforms() {
        assert_eq!(
            detect_platform("https://www.youtube.com/watch?v=abc"),
            Platform::YouTube
        );
        assert_eq!(
            detect_platform("https://youtu.be/abc123"),
            Platform::YouTube
        );
        assert_eq!(
            detect_platform("https://music.youtube.com/watch?v=abc"),
            Platform::YouTube
        );
        assert_eq!(
            detect_platform("https://www.instagram.com/reel/xyz/"),
            Platform::Instagram
        );
        assert_eq!(
            detect_platform("https://www.facebook.com/watch/?v=1"),
            Platform::Facebook
        );
        assert_eq!(detect_platform("https://fb.watch/abc/"), Platform::Facebook);
        assert_eq!(
            detect_platform("https://x.com/user/status/1"),
            Platform::Twitter
        );
        assert_eq!(
            detect_platform("https://twitter.com/user/status/1"),
            Platform::Twitter
        );
        assert_eq!(
            detect_platform("https://www.tiktok.com/@user/video/1"),
            Platform::TikTok
        );
        assert_eq!(detect_platform("https://vimeo.com/12345"), Platform::Vimeo);
        assert_eq!(
            detect_platform("https://www.dailymotion.com/video/x1"),
            Platform::Dailymotion
        );
        assert_eq!(
            detect_platform("https://soundcloud.com/artist/track"),
            Platform::SoundCloud
        );
        assert_eq!(
            detect_platform("https://www.twitch.tv/channel"),
            Platform::Twitch
        );
        assert_eq!(
            detect_platform("https://www.reddit.com/r/videos/comments/1"),
            Platform::Reddit
        );
        assert_eq!(
            detect_platform("https://www.bilibili.com/video/BV1"),
            Platform::Bilibili
        );
        assert_eq!(
            detect_platform("https://www.pinterest.com/pin/1/"),
            Platform::Pinterest
        );
        assert_eq!(
            detect_platform("https://www.snapchat.com/add/user"),
            Platform::Snapchat
        );
        assert_eq!(
            detect_platform("https://www.linkedin.com/posts/1"),
            Platform::LinkedIn
        );
        assert_eq!(
            detect_platform("https://www.tumblr.com/blog/1"),
            Platform::Tumblr
        );
        assert_eq!(
            detect_platform("https://www.mixcloud.com/user/show/"),
            Platform::Mixcloud
        );
        assert_eq!(
            detect_platform("https://artist.bandcamp.com/track/song"),
            Platform::Bandcamp
        );
    }

    #[test]
    fn detects_bare_and_unknown_hosts() {
        assert_eq!(detect_platform("youtube.com/watch?v=1"), Platform::YouTube);
        assert_eq!(
            detect_platform("instagram.com/reel/xyz"),
            Platform::Instagram
        );
        assert_eq!(
            detect_platform("https://example.com/video.mp4"),
            Platform::Generic
        );
        assert_eq!(detect_platform("not a url"), Platform::Generic);
        assert_eq!(detect_platform(""), Platform::Generic);
        // Suffix-aware: lookalike hosts must not match.
        assert_eq!(
            detect_platform("https://notyoutube.com/watch"),
            Platform::Generic
        );
        assert_eq!(
            detect_platform("https://youtube.com.evil.example/watch"),
            Platform::Generic
        );
    }

    #[test]
    fn supported_urls_match_kotlin_looks_like_media_url() {
        assert!(is_supported_url("https://youtu.be/abc123"));
        assert!(is_supported_url("instagram.com/reel/xyz"));
        assert!(is_supported_url("https://www.youtube.com/watch?v=1"));
        assert!(is_supported_url("https://example.com/video.mp4"));
        assert!(is_supported_url("fb.watch/abc"));
        assert!(!is_supported_url("arijit singh songs"));
        assert!(!is_supported_url(""));
        assert!(!is_supported_url("   "));
        assert!(!is_supported_url("ftp://example.com/file.mp4"));
        assert!(!is_supported_url("justoneword"));
        assert!(!is_supported_url("https://doubleclick.net/ad"));
    }

    #[test]
    fn blocks_ad_and_tracker_hosts() {
        assert!(is_ad_or_tracker_url("https://doubleclick.net/ad.js"));
        assert!(is_ad_or_tracker_url("https://ads.doubleclick.net/x"));
        assert!(is_ad_or_tracker_url(
            "https://www.googlesyndication.com/pagead/ads"
        ));
        assert!(is_ad_or_tracker_url("https://adservice.google.com/x"));
        assert!(is_ad_or_tracker_url("https://taboola.com/lib.js"));
        assert!(!is_ad_or_tracker_url("https://www.youtube.com/watch?v=1"));
        assert!(!is_ad_or_tracker_url("https://notdoubleclick.net/x"));
        assert!(!is_ad_or_tracker_url("not a url"));
        assert!(!is_ad_or_tracker_url(""));
    }

    #[test]
    fn classifies_urls_and_searches() {
        assert_eq!(
            classify_input("https://youtu.be/abc123"),
            InputKind::Url("https://youtu.be/abc123".to_string())
        );
        assert_eq!(
            classify_input("  youtube.com/watch?v=1&utm_source=share  "),
            InputKind::Url("https://youtube.com/watch?v=1".to_string())
        );
        assert_eq!(
            classify_input("arijit singh songs"),
            InputKind::Search("arijit singh songs".to_string())
        );
        assert_eq!(classify_input(""), InputKind::Search(String::new()));
        assert_eq!(
            classify_input("  lo-fi beats "),
            InputKind::Search("lo-fi beats".to_string())
        );
    }

    #[test]
    fn normalizes_urls() {
        // Kotlin parity: normalizeUrl("youtube.com/watch?v=1").
        assert_eq!(
            normalize_url("youtube.com/watch?v=1").unwrap(),
            "https://youtube.com/watch?v=1"
        );
        assert_eq!(
            normalize_url("https://www.youtube.com/watch?v=1").unwrap(),
            "https://www.youtube.com/watch?v=1"
        );
        assert_eq!(
            normalize_url("  https://youtu.be/abc  ").unwrap(),
            "https://youtu.be/abc"
        );
    }

    #[test]
    fn normalize_strips_tracking_params() {
        assert_eq!(
            normalize_url(
                "youtube.com/watch?v=1&utm_source=share&utm_medium=app&fbclid=xyz&si=abc&t=42"
            )
            .unwrap(),
            "https://youtube.com/watch?v=1&t=42"
        );
        assert_eq!(
            normalize_url("https://youtu.be/abc?si=only").unwrap(),
            "https://youtu.be/abc"
        );
        // Case-insensitive parameter names.
        assert_eq!(
            normalize_url("https://example.com/v?UTM_SOURCE=x&keep=1").unwrap(),
            "https://example.com/v?keep=1"
        );
    }

    #[test]
    fn normalize_rejects_invalid_urls() {
        assert!(normalize_url("").is_err());
        assert!(normalize_url("   ").is_err());
        assert!(normalize_url("not a url").is_err());
        assert!(normalize_url("ftp://example.com/file").is_err());
        assert!(normalize_url("https://").is_err());
    }
}
