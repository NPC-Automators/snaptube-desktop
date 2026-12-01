//! Platform identity and static site definitions.
//!
//! Port of the platform list in the Kotlin `SiteCatalog.kt`
//! (`featuredPlatforms`). Wave 1 covered the contract's platforms;
//! Wave 2 adds the remaining five Kotlin catalog brands — OK.ru,
//! Rumble, SnackVideo, Audiomack and Kick — as dedicated variants, so
//! every Kotlin catalog entry now maps one-to-one onto a variant
//! (Snapchat and Tumblr remain Rust-side extras, plus `Generic`).
//! The full catalog entries (base URLs, search / audio flags) live in
//! `sites.rs`; this module owns the `Platform` enum itself and the
//! static `SiteDefinition` record shape shared by the catalog.

use serde::{Deserialize, Serialize};

/// A media platform a URL (or a downloaded item) can belong to.
///
/// Serialized with lowercase names (`"youtube"`, `"soundcloud"`, …)
/// so values crossing the Tauri boundary match the Kotlin/JS side,
/// where platforms were identified by the lowercase `SiteEntry.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    YouTube,
    Instagram,
    Facebook,
    Twitter,
    TikTok,
    Vimeo,
    Dailymotion,
    SoundCloud,
    Twitch,
    Reddit,
    Bilibili,
    Pinterest,
    Snapchat,
    LinkedIn,
    Tumblr,
    Mixcloud,
    Bandcamp,
    OkRu,
    Rumble,
    SnackVideo,
    Audiomack,
    Kick,
    Generic,
}

impl Platform {
    /// Human-readable platform name, matching the titles used by the
    /// Kotlin `SiteCatalog` (e.g. Twitter is presented as "Twitter/X"
    /// and an unknown site falls back to a generic label).
    pub fn display_name(&self) -> &'static str {
        match self {
            Platform::YouTube => "YouTube",
            Platform::Instagram => "Instagram",
            Platform::Facebook => "Facebook",
            Platform::Twitter => "Twitter/X",
            Platform::TikTok => "TikTok",
            Platform::Vimeo => "Vimeo",
            Platform::Dailymotion => "Dailymotion",
            Platform::SoundCloud => "SoundCloud",
            Platform::Twitch => "Twitch",
            Platform::Reddit => "Reddit",
            Platform::Bilibili => "Bilibili",
            Platform::Pinterest => "Pinterest",
            Platform::Snapchat => "Snapchat",
            Platform::LinkedIn => "LinkedIn",
            Platform::Tumblr => "Tumblr",
            Platform::Mixcloud => "Mixcloud",
            Platform::Bandcamp => "Bandcamp",
            Platform::OkRu => "OK.ru",
            Platform::Rumble => "Rumble",
            Platform::SnackVideo => "SnackVideo",
            Platform::Audiomack => "Audiomack",
            Platform::Kick => "Kick",
            Platform::Generic => "Generic",
        }
    }

    /// Host names (and host suffixes) that identify this platform in a
    /// URL, ported from the `domain` fields — plus the well-known
    /// short-link hosts the Kotlin `detectPlatform` special-cased
    /// (`youtu.be` for YouTube, `twitter.com` for Twitter/X,
    /// `fb.watch` for Facebook).
    ///
    /// `Generic` matches no host, so it returns an empty slice: it is
    /// the fallback for URLs no known platform claims.
    pub fn host_hints(&self) -> &'static [&'static str] {
        match self {
            Platform::YouTube => &["youtube.com", "youtu.be"],
            Platform::Instagram => &["instagram.com"],
            Platform::Facebook => &["facebook.com", "fb.watch", "fb.com"],
            Platform::Twitter => &["x.com", "twitter.com"],
            Platform::TikTok => &["tiktok.com"],
            Platform::Vimeo => &["vimeo.com"],
            Platform::Dailymotion => &["dailymotion.com", "dai.ly"],
            Platform::SoundCloud => &["soundcloud.com"],
            Platform::Twitch => &["twitch.tv"],
            Platform::Reddit => &["reddit.com", "redd.it"],
            Platform::Bilibili => &["bilibili.com", "b23.tv"],
            Platform::Pinterest => &["pinterest.com", "pin.it"],
            Platform::Snapchat => &["snapchat.com"],
            Platform::LinkedIn => &["linkedin.com"],
            Platform::Tumblr => &["tumblr.com"],
            Platform::Mixcloud => &["mixcloud.com"],
            Platform::Bandcamp => &["bandcamp.com"],
            Platform::OkRu => &["ok.ru"],
            Platform::Rumble => &["rumble.com"],
            Platform::SnackVideo => &["snackvideo.com"],
            Platform::Audiomack => &["audiomack.com"],
            Platform::Kick => &["kick.com"],
            Platform::Generic => &[],
        }
    }
}

/// Static description of one supported site.
///
/// All fields are compile-time constants (`&'static str` / `bool`), so
/// definitions are cheap to construct and `Copy`; `sites::catalog()`
/// builds the full list from these records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteDefinition {
    /// The platform this definition describes.
    pub platform: Platform,
    /// Human-readable site name (the platform's display name).
    pub name: &'static str,
    /// Canonical base URL of the site, as in the Kotlin catalog.
    pub base_url: &'static str,
    /// Whether the site itself offers a searchable catalogue.
    pub supports_search: bool,
    /// Whether the site is primarily about audio (music / mixes),
    /// rather than video.
    pub audio_focused: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every variant, for tests that sweep the whole enum.
    const ALL: [Platform; 23] = [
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
        Platform::Generic,
    ];

    #[test]
    fn display_names_match_kotlin_catalog_titles() {
        assert_eq!(Platform::YouTube.display_name(), "YouTube");
        assert_eq!(Platform::Instagram.display_name(), "Instagram");
        assert_eq!(Platform::Facebook.display_name(), "Facebook");
        assert_eq!(Platform::Twitter.display_name(), "Twitter/X");
        assert_eq!(Platform::TikTok.display_name(), "TikTok");
        assert_eq!(Platform::Vimeo.display_name(), "Vimeo");
        assert_eq!(Platform::Dailymotion.display_name(), "Dailymotion");
        assert_eq!(Platform::SoundCloud.display_name(), "SoundCloud");
        assert_eq!(Platform::Twitch.display_name(), "Twitch");
        assert_eq!(Platform::Reddit.display_name(), "Reddit");
        assert_eq!(Platform::Bilibili.display_name(), "Bilibili");
        assert_eq!(Platform::Pinterest.display_name(), "Pinterest");
        assert_eq!(Platform::Snapchat.display_name(), "Snapchat");
        assert_eq!(Platform::LinkedIn.display_name(), "LinkedIn");
        assert_eq!(Platform::Tumblr.display_name(), "Tumblr");
        assert_eq!(Platform::Mixcloud.display_name(), "Mixcloud");
        assert_eq!(Platform::Bandcamp.display_name(), "Bandcamp");
        assert_eq!(Platform::OkRu.display_name(), "OK.ru");
        assert_eq!(Platform::Rumble.display_name(), "Rumble");
        assert_eq!(Platform::SnackVideo.display_name(), "SnackVideo");
        assert_eq!(Platform::Audiomack.display_name(), "Audiomack");
        assert_eq!(Platform::Kick.display_name(), "Kick");
        assert_eq!(Platform::Generic.display_name(), "Generic");
    }

    #[test]
    fn display_names_are_non_empty_and_unique() {
        for (i, platform) in ALL.iter().enumerate() {
            assert!(!platform.display_name().is_empty());
            for other in &ALL[i + 1..] {
                assert_ne!(platform.display_name(), other.display_name());
            }
        }
    }

    #[test]
    fn host_hints_cover_primary_domains_from_kotlin_catalog() {
        assert!(Platform::YouTube.host_hints().contains(&"youtube.com"));
        assert!(Platform::Instagram.host_hints().contains(&"instagram.com"));
        assert!(Platform::Facebook.host_hints().contains(&"facebook.com"));
        assert!(Platform::Twitter.host_hints().contains(&"x.com"));
        assert!(Platform::TikTok.host_hints().contains(&"tiktok.com"));
        assert!(Platform::Vimeo.host_hints().contains(&"vimeo.com"));
        assert!(Platform::Dailymotion
            .host_hints()
            .contains(&"dailymotion.com"));
        assert!(Platform::SoundCloud
            .host_hints()
            .contains(&"soundcloud.com"));
        assert!(Platform::Twitch.host_hints().contains(&"twitch.tv"));
        assert!(Platform::Reddit.host_hints().contains(&"reddit.com"));
        assert!(Platform::Bilibili.host_hints().contains(&"bilibili.com"));
        assert!(Platform::Pinterest.host_hints().contains(&"pinterest.com"));
        assert!(Platform::Snapchat.host_hints().contains(&"snapchat.com"));
        assert!(Platform::LinkedIn.host_hints().contains(&"linkedin.com"));
        assert!(Platform::Tumblr.host_hints().contains(&"tumblr.com"));
        assert!(Platform::Mixcloud.host_hints().contains(&"mixcloud.com"));
        assert!(Platform::Bandcamp.host_hints().contains(&"bandcamp.com"));
        assert!(Platform::OkRu.host_hints().contains(&"ok.ru"));
        assert!(Platform::Rumble.host_hints().contains(&"rumble.com"));
        assert!(Platform::SnackVideo
            .host_hints()
            .contains(&"snackvideo.com"));
        assert!(Platform::Audiomack.host_hints().contains(&"audiomack.com"));
        assert!(Platform::Kick.host_hints().contains(&"kick.com"));
    }

    #[test]
    fn host_hints_include_kotlin_special_cased_short_hosts() {
        // SiteCatalog.detectPlatform special-cases these hosts.
        assert!(Platform::YouTube.host_hints().contains(&"youtu.be"));
        assert!(Platform::Twitter.host_hints().contains(&"twitter.com"));
        assert!(Platform::Facebook.host_hints().contains(&"fb.watch"));
    }

    #[test]
    fn generic_has_no_host_hints() {
        assert!(Platform::Generic.host_hints().is_empty());
    }

    #[test]
    fn host_hints_are_lowercase_bare_hosts_and_unique_across_platforms() {
        for (i, platform) in ALL.iter().enumerate() {
            for hint in platform.host_hints() {
                assert_eq!(*hint, hint.to_lowercase());
                assert!(!hint.contains("://"), "hint {hint} is not a bare host");
                assert!(!hint.starts_with('.'), "hint {hint} has a leading dot");
                for other in &ALL[i + 1..] {
                    assert!(
                        !other.host_hints().contains(hint),
                        "host hint {hint} claimed by two platforms"
                    );
                }
            }
        }
    }

    #[test]
    fn platforms_serialize_to_lowercase_names() {
        assert_eq!(
            serde_json::to_string(&Platform::YouTube).unwrap(),
            "\"youtube\""
        );
        assert_eq!(
            serde_json::to_string(&Platform::SoundCloud).unwrap(),
            "\"soundcloud\""
        );
        assert_eq!(
            serde_json::to_string(&Platform::TikTok).unwrap(),
            "\"tiktok\""
        );
        assert_eq!(
            serde_json::to_string(&Platform::Generic).unwrap(),
            "\"generic\""
        );
        // Kotlin SiteEntry ids for the Wave-2 brands.
        assert_eq!(serde_json::to_string(&Platform::OkRu).unwrap(), "\"okru\"");
        assert_eq!(
            serde_json::to_string(&Platform::SnackVideo).unwrap(),
            "\"snackvideo\""
        );
        assert_eq!(serde_json::to_string(&Platform::Kick).unwrap(), "\"kick\"");
    }

    #[test]
    fn platforms_round_trip_through_serde() {
        for platform in ALL {
            let json = serde_json::to_string(&platform).unwrap();
            let parsed: Platform = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, platform);
        }
        let twitter: Platform = serde_json::from_str("\"twitter\"").unwrap();
        assert_eq!(twitter, Platform::Twitter);
    }

    #[test]
    fn site_definition_holds_static_fields() {
        let def = SiteDefinition {
            platform: Platform::SoundCloud,
            name: Platform::SoundCloud.display_name(),
            base_url: "https://soundcloud.com/discover",
            supports_search: true,
            audio_focused: true,
        };
        assert_eq!(def.platform, Platform::SoundCloud);
        assert_eq!(def.name, "SoundCloud");
        assert_eq!(def.base_url, "https://soundcloud.com/discover");
        assert!(def.supports_search);
        assert!(def.audio_focused);

        // SiteDefinition is Copy: copying it leaves the original usable.
        let copied = def;
        assert_eq!(copied, def);
    }
}
