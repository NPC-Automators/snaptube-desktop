//! Integration tests for URL platform detection, ad/tracker blocking
//! and raw-input classification.
//!
//! Exercises only the public `snaptube_core` API named in
//! `rust/CONTRACT.md` (`detect`, `site`, `sites`), the way downstream
//! crates (engine / Tauri app) consume it:
//!
//! - `detect::detect_platform` — one representative URL per contract
//!   `Platform`, plus short-link hosts and lookalike-host negatives.
//! - `detect::is_ad_or_tracker_url` — the blocklist hosts ported from
//!   the Kotlin `SiteCatalog` / More-hub shield, plus negatives.
//! - `detect::classify_input` — URLs (fully-qualified, bare, and with
//!   tracking parameters) become `InputKind::Url` in normalised form;
//!   everything else becomes `InputKind::Search`.
//! - `detect::is_supported_url` / `detect::normalize_url` — the
//!   supporting predicates and normaliser `classify_input` builds on.

use snaptube_core::detect::{
    classify_input, detect_platform, is_ad_or_tracker_url, is_supported_url, normalize_url,
    InputKind,
};
use snaptube_core::sites::{catalog, site_for};
use snaptube_core::Platform;

// ---------------------------------------------------------------------------
// detect_platform: one URL per contract platform
// ---------------------------------------------------------------------------

/// One representative, realistic URL for every non-`Generic` platform
/// in the contract's `Platform` enum, in contract order.
const PLATFORM_URLS: &[(Platform, &str)] = &[
    (
        Platform::YouTube,
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    ),
    (
        Platform::Instagram,
        "https://www.instagram.com/reel/C8example/",
    ),
    (
        Platform::Facebook,
        "https://www.facebook.com/watch/?v=1234567890",
    ),
    (
        Platform::Twitter,
        "https://x.com/someuser/status/1234567890",
    ),
    (
        Platform::TikTok,
        "https://www.tiktok.com/@someuser/video/7300000000000000000",
    ),
    (Platform::Vimeo, "https://vimeo.com/76979871"),
    (
        Platform::Dailymotion,
        "https://www.dailymotion.com/video/x8example",
    ),
    (
        Platform::SoundCloud,
        "https://soundcloud.com/someartist/some-track",
    ),
    (Platform::Twitch, "https://www.twitch.tv/somechannel"),
    (
        Platform::Reddit,
        "https://www.reddit.com/r/videos/comments/abc123/some_title/",
    ),
    (
        Platform::Bilibili,
        "https://www.bilibili.com/video/BV1xx411c7mD",
    ),
    (
        Platform::Pinterest,
        "https://www.pinterest.com/pin/123456789012345678/",
    ),
    (Platform::Snapchat, "https://www.snapchat.com/add/someuser"),
    (
        Platform::LinkedIn,
        "https://www.linkedin.com/posts/someuser_example",
    ),
    (
        Platform::Tumblr,
        "https://www.tumblr.com/someblog/123456789",
    ),
    (
        Platform::Mixcloud,
        "https://www.mixcloud.com/someuser/some-show/",
    ),
    (
        Platform::Bandcamp,
        "https://someartist.bandcamp.com/track/some-track",
    ),
    // Wave-2 brands: the remaining Kotlin catalog entries.
    (Platform::OkRu, "https://ok.ru/video/123456789"),
    (Platform::Rumble, "https://rumble.com/v123abc-example.html"),
    (
        Platform::SnackVideo,
        "https://www.snackvideo.com/@someuser/video/123",
    ),
    (
        Platform::Audiomack,
        "https://audiomack.com/someartist/song/some-track",
    ),
    (Platform::Kick, "https://kick.com/somechannel"),
];

#[test]
fn detects_one_url_per_contract_platform() {
    // The table must cover every platform except the Generic fallback.
    assert_eq!(PLATFORM_URLS.len(), 22);
    for (expected, url) in PLATFORM_URLS {
        assert_eq!(
            &detect_platform(url),
            expected,
            "URL {url} should detect as {expected:?}"
        );
    }
}

#[test]
fn unknown_and_non_platform_urls_are_generic() {
    assert_eq!(
        detect_platform("https://example.com/video.mp4"),
        Platform::Generic
    );
    assert_eq!(
        detect_platform("https://media.example.org/watch/1"),
        Platform::Generic
    );
    assert_eq!(detect_platform("not a url"), Platform::Generic);
    assert_eq!(detect_platform(""), Platform::Generic);
    assert_eq!(detect_platform("   "), Platform::Generic);
}

#[test]
fn detects_short_link_and_alias_hosts() {
    // Short / alias hosts special-cased by the Kotlin detectPlatform.
    assert_eq!(
        detect_platform("https://youtu.be/dQw4w9WgXcQ"),
        Platform::YouTube
    );
    assert_eq!(
        detect_platform("https://fb.watch/abc123/"),
        Platform::Facebook
    );
    assert_eq!(
        detect_platform("https://fb.com/somepage"),
        Platform::Facebook
    );
    assert_eq!(
        detect_platform("https://twitter.com/someuser/status/1"),
        Platform::Twitter
    );
    assert_eq!(
        detect_platform("https://dai.ly/x8example"),
        Platform::Dailymotion
    );
    assert_eq!(detect_platform("https://redd.it/abc123"), Platform::Reddit);
    assert_eq!(detect_platform("https://b23.tv/abc123"), Platform::Bilibili);
    assert_eq!(
        detect_platform("https://pin.it/abc123"),
        Platform::Pinterest
    );
    assert_eq!(
        detect_platform("https://lnkd.in/abc123"),
        Platform::LinkedIn
    );
    assert_eq!(
        detect_platform("https://instagr.am/p/C8example/"),
        Platform::Instagram
    );
}

#[test]
fn detects_subdomains_bare_hosts_and_uppercase_hosts() {
    assert_eq!(
        detect_platform("https://music.youtube.com/watch?v=abc"),
        Platform::YouTube
    );
    assert_eq!(
        detect_platform("https://m.youtube.com/watch?v=abc"),
        Platform::YouTube
    );
    assert_eq!(
        detect_platform("youtube.com/watch?v=abc"),
        Platform::YouTube
    );
    assert_eq!(
        detect_platform("instagram.com/reel/xyz"),
        Platform::Instagram
    );
    assert_eq!(
        detect_platform("https://WWW.TIKTOK.COM/@user/video/1"),
        Platform::TikTok
    );
    assert_eq!(
        detect_platform("https://player.vimeo.com/video/76979871"),
        Platform::Vimeo
    );
}

#[test]
fn lookalike_hosts_do_not_match_a_platform() {
    // Host matching is suffix-aware: a hint must be the host itself or
    // a parent domain of it, never a substring / prefix.
    assert_eq!(
        detect_platform("https://notyoutube.com/watch"),
        Platform::Generic
    );
    assert_eq!(
        detect_platform("https://youtube.com.evil.example/watch"),
        Platform::Generic
    );
    assert_eq!(
        detect_platform("https://faketikTok.example.com/video/1"),
        Platform::Generic
    );
    assert_eq!(
        detect_platform("https://instagram.com.example.net/p/1/"),
        Platform::Generic
    );
}

#[test]
fn every_host_hint_detects_as_its_own_platform() {
    // Cross-check site.rs against detect.rs through the public API:
    // a URL built on any advertised host hint must detect back to the
    // platform that advertises it.
    for (platform, _) in PLATFORM_URLS {
        assert!(
            !platform.host_hints().is_empty(),
            "{platform:?} should advertise at least one host hint"
        );
        for hint in platform.host_hints() {
            let url = format!("https://{hint}/some/path");
            assert_eq!(
                &detect_platform(&url),
                platform,
                "host hint {hint} should detect as {platform:?}"
            );
        }
    }
    assert!(Platform::Generic.host_hints().is_empty());
}

#[test]
fn catalog_base_urls_detect_as_their_platform() {
    // Cross-check sites.rs against detect.rs: each catalog entry's
    // base URL belongs to the platform the entry describes.
    for site in catalog() {
        if site.base_url.is_empty() {
            // Only the Generic fallback has no home page.
            assert_eq!(site.platform, Platform::Generic);
            continue;
        }
        assert_eq!(
            detect_platform(site.base_url),
            site.platform,
            "catalog base_url {} should detect as {:?}",
            site.base_url,
            site.platform
        );
        assert_eq!(site_for(site.platform).platform, site.platform);
    }
}

// ---------------------------------------------------------------------------
// is_ad_or_tracker_url: blocklist hosts and negatives
// ---------------------------------------------------------------------------

/// Representative URLs on blocklisted ad / tracker hosts (contract:
/// "blocklist hosts from DownloadTabScreen/More hub").
const AD_TRACKER_URLS: &[&str] = &[
    "https://doubleclick.net/ad.js",
    "https://ads.doubleclick.net/gampad/ads",
    "https://www.googlesyndication.com/pagead/js/adsbygoogle.js",
    "https://adservice.google.com/adsid/integrator.js",
    "https://www.googleadservices.com/pagead/conversion.js",
    "https://ads.yahoo.com/st?ad=1",
    "https://2mdn.net/dfp/creative.js",
    "https://static.2o7.net/s/code.js",
    "https://adnxs.com/ttj?id=1",
    "https://ads.criteo.com/js/ld/publishertag.js",
    "https://cdn.taboola.com/libtrc/sdk.js",
    "https://widgets.outbrain.com/outbrain.js",
    "https://secure.scorecardresearch.com/beacon.js",
    "https://cdn.applovin.com/sdk.js",
    "https://events.inmobi.com/tracker",
    "https://cdn.mbridge.com/sdk.js",
    "https://z.moatads.com/pixel.gif",
    "https://360yield.com/pixel",
    "https://101com.com/track",
    "https://101order.com/track",
    "https://www.pubnative.net/sdk.js",
    "https://api.pangleglobal.com/tracking",
    "https://sdk.vungle.com/api/track",
];

#[test]
fn blocks_ad_and_tracker_urls() {
    for url in AD_TRACKER_URLS {
        assert!(is_ad_or_tracker_url(url), "{url} should be blocked");
        // Blocked URLs are never supported download inputs.
        assert!(!is_supported_url(url), "{url} should not be supported");
        // ...but they still parse as some (generic) host, not a platform.
        assert_eq!(detect_platform(url), Platform::Generic);
    }
}

#[test]
fn does_not_block_platform_or_ordinary_urls() {
    for (_, url) in PLATFORM_URLS {
        assert!(!is_ad_or_tracker_url(url), "{url} should not be blocked");
    }
    assert!(!is_ad_or_tracker_url("https://example.com/video.mp4"));
    // Suffix-aware matching: lookalike hosts are not blocklisted.
    assert!(!is_ad_or_tracker_url("https://notdoubleclick.net/ad.js"));
    assert!(!is_ad_or_tracker_url(
        "https://doubleclick.net.evil.example/ad.js"
    ));
    // Unparseable / empty input is not blocked.
    assert!(!is_ad_or_tracker_url("not a url"));
    assert!(!is_ad_or_tracker_url(""));
}

// ---------------------------------------------------------------------------
// is_supported_url / normalize_url
// ---------------------------------------------------------------------------

#[test]
fn supported_urls_cover_platforms_and_generic_hosts() {
    for (_, url) in PLATFORM_URLS {
        assert!(is_supported_url(url), "{url} should be supported");
    }
    assert!(is_supported_url("https://example.com/video.mp4"));
    assert!(is_supported_url("youtube.com/watch?v=1"));
    assert!(is_supported_url("fb.watch/abc123"));
    assert!(is_supported_url("http://vimeo.com/76979871"));
}

#[test]
fn unsupported_inputs_are_rejected() {
    assert!(!is_supported_url(""));
    assert!(!is_supported_url("   "));
    assert!(!is_supported_url("arijit singh songs"));
    assert!(!is_supported_url("justoneword"));
    assert!(!is_supported_url("ftp://example.com/file.mp4"));
    assert!(!is_supported_url("https://doubleclick.net/ad"));
}

#[test]
fn normalize_url_adds_https_and_strips_tracking_params() {
    assert_eq!(
        normalize_url("youtube.com/watch?v=1").unwrap(),
        "https://youtube.com/watch?v=1"
    );
    assert_eq!(
        normalize_url("https://youtu.be/abc?si=only-tracking").unwrap(),
        "https://youtu.be/abc"
    );
    assert_eq!(
        normalize_url(
            "https://www.youtube.com/watch?v=1&utm_source=share&utm_medium=app&fbclid=xyz&t=42"
        )
        .unwrap(),
        "https://www.youtube.com/watch?v=1&t=42"
    );
    assert!(normalize_url("").is_err());
    assert!(normalize_url("not a url").is_err());
    assert!(normalize_url("ftp://example.com/file.mp4").is_err());
}

// ---------------------------------------------------------------------------
// classify_input: Url vs Search
// ---------------------------------------------------------------------------

#[test]
fn classify_input_treats_full_urls_as_urls() {
    assert_eq!(
        classify_input("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
        InputKind::Url("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string())
    );
    assert_eq!(
        classify_input("https://youtu.be/dQw4w9WgXcQ"),
        InputKind::Url("https://youtu.be/dQw4w9WgXcQ".to_string())
    );
    assert_eq!(
        classify_input("https://vimeo.com/76979871"),
        InputKind::Url("https://vimeo.com/76979871".to_string())
    );
    // Generic (non-catalog) media URLs are still URLs, not searches.
    assert_eq!(
        classify_input("https://example.com/video.mp4"),
        InputKind::Url("https://example.com/video.mp4".to_string())
    );
}

#[test]
fn classify_input_treats_bare_domains_as_normalised_urls() {
    assert_eq!(
        classify_input("youtube.com/watch?v=1"),
        InputKind::Url("https://youtube.com/watch?v=1".to_string())
    );
    assert_eq!(
        classify_input("instagram.com/reel/C8example/"),
        InputKind::Url("https://instagram.com/reel/C8example/".to_string())
    );
    assert_eq!(
        classify_input("fb.watch/abc123"),
        InputKind::Url("https://fb.watch/abc123".to_string())
    );
    // Surrounding whitespace is trimmed before classification.
    assert_eq!(
        classify_input("  https://soundcloud.com/artist/track  "),
        InputKind::Url("https://soundcloud.com/artist/track".to_string())
    );
}

#[test]
fn classify_input_strips_tracking_params_from_urls() {
    assert_eq!(
        classify_input("youtube.com/watch?v=1&utm_source=share"),
        InputKind::Url("https://youtube.com/watch?v=1".to_string())
    );
    assert_eq!(
        classify_input("https://youtu.be/abc123?si=xyz&utm_campaign=share"),
        InputKind::Url("https://youtu.be/abc123".to_string())
    );
    assert_eq!(
        classify_input("https://example.com/v?fbclid=xyz&keep=1"),
        InputKind::Url("https://example.com/v?keep=1".to_string())
    );
}

#[test]
fn classify_input_detects_the_same_platform_after_classification() {
    // End-to-end: whatever classify_input calls a URL, detect_platform
    // must attribute to the platform of the original input.
    for (expected, url) in PLATFORM_URLS {
        match classify_input(url) {
            InputKind::Url(normalized) => {
                assert_eq!(
                    &detect_platform(&normalized),
                    expected,
                    "classified URL {normalized} (from {url}) lost its platform"
                );
            }
            InputKind::Search(text) => {
                panic!("{url} should classify as Url, got Search({text:?})");
            }
        }
    }
}

#[test]
fn classify_input_treats_free_text_as_search() {
    assert_eq!(
        classify_input("arijit singh songs"),
        InputKind::Search("arijit singh songs".to_string())
    );
    assert_eq!(
        classify_input("lo-fi beats to relax to"),
        InputKind::Search("lo-fi beats to relax to".to_string())
    );
    assert_eq!(
        classify_input("how to download a video"),
        InputKind::Search("how to download a video".to_string())
    );
    // A single word with no dot is not a domain.
    assert_eq!(
        classify_input("justoneword"),
        InputKind::Search("justoneword".to_string())
    );
    // Search text is trimmed, interior spacing is preserved.
    assert_eq!(
        classify_input("  bangla natok 2024  "),
        InputKind::Search("bangla natok 2024".to_string())
    );
}

#[test]
fn classify_input_treats_empty_and_non_http_input_as_search() {
    assert_eq!(classify_input(""), InputKind::Search(String::new()));
    assert_eq!(classify_input("   "), InputKind::Search(String::new()));
    // Non-http(s) schemes are not download URLs.
    assert_eq!(
        classify_input("ftp://example.com/file.mp4"),
        InputKind::Search("ftp://example.com/file.mp4".to_string())
    );
    // Ad/tracker URLs are blocked, so they never classify as Url.
    assert_eq!(
        classify_input("https://doubleclick.net/ad.js"),
        InputKind::Search("https://doubleclick.net/ad.js".to_string())
    );
}
