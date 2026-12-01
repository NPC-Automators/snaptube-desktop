//! Site catalog: the Rust port of `data/SiteCatalog.kt`
//! (`SiteCatalog.featuredPlatforms`).
//!
//! The Kotlin catalog lists 20 entries, and since Wave 2 every one of
//! them maps one-to-one onto a [`Platform`] variant (Wave 1 left OK.ru,
//! Rumble, SnackVideo, Audiomack and Kick unmapped; they now have
//! dedicated variants in `site.rs`). Conversely, `Platform` has two
//! variants the Kotlin catalog does not list — Snapchat and Tumblr —
//! plus `Generic` itself; they are included here (after the Kotlin
//! entries) so that [`catalog`] holds exactly one definition per
//! `Platform` variant and [`site_for`] can answer for every platform.
//!
//! Field mapping from the Kotlin `SiteEntry`:
//! - `name` is the Kotlin `title` (so Twitter is `"Twitter/X"` and
//!   LinkedIn keeps its Kotlin title `"LinkedIn Video"`).
//! - `base_url` is the Kotlin `url`.
//! - `audio_focused` is true for the Kotlin `category == "Music"`
//!   entries: SoundCloud, Bandcamp, Mixcloud and Audiomack.
//! - `supports_search` is true only where yt-dlp offers a native search
//!   extractor for the site: YouTube (`ytsearch`) and SoundCloud
//!   (`scsearch`). Every other site is reached by URL only.

use crate::site::{Platform, SiteDefinition};

/// Build a single definition; keeps the catalog table below terse.
const fn def(
    platform: Platform,
    name: &'static str,
    base_url: &'static str,
    supports_search: bool,
    audio_focused: bool,
) -> SiteDefinition {
    SiteDefinition {
        platform,
        name,
        base_url,
        supports_search,
        audio_focused,
    }
}

/// The full catalog, constructed fresh on each call.
///
/// Constructing the definitions inline (rather than cloning them out of
/// a static table) keeps this module independent of whether `Platform`
/// / `SiteDefinition` derive `Clone` or `Copy`.
fn definitions() -> Vec<SiteDefinition> {
    vec![
        // --- Kotlin `featuredPlatforms`, in Kotlin order ----------------
        // SiteEntry(id="youtube", category="Video", featured=true)
        def(
            Platform::YouTube,
            "YouTube",
            "https://www.youtube.com/",
            true,
            false,
        ),
        // SiteEntry(id="instagram", category="Social", featured=true)
        def(
            Platform::Instagram,
            "Instagram",
            "https://www.instagram.com/",
            false,
            false,
        ),
        // SiteEntry(id="facebook", category="Social", featured=true);
        // the Kotlin url is the Watch feed.
        def(
            Platform::Facebook,
            "Facebook",
            "https://www.facebook.com/watch/",
            false,
            false,
        ),
        // SiteEntry(id="twitter", title="Twitter/X", url=https://x.com/)
        def(
            Platform::Twitter,
            "Twitter/X",
            "https://x.com/",
            false,
            false,
        ),
        // SiteEntry(id="tiktok", category="Short Video", featured=true)
        def(
            Platform::TikTok,
            "TikTok",
            "https://www.tiktok.com/",
            false,
            false,
        ),
        // SiteEntry(id="vimeo", category="Video", featured=true)
        def(Platform::Vimeo, "Vimeo", "https://vimeo.com/", false, false),
        // SiteEntry(id="dailymotion", category="Video")
        def(
            Platform::Dailymotion,
            "Dailymotion",
            "https://www.dailymotion.com/",
            false,
            false,
        ),
        // SiteEntry(id="soundcloud", category="Music"); the Kotlin url
        // is the Discover page.
        def(
            Platform::SoundCloud,
            "SoundCloud",
            "https://soundcloud.com/discover",
            true,
            true,
        ),
        // SiteEntry(id="twitch", category="Live")
        def(
            Platform::Twitch,
            "Twitch",
            "https://www.twitch.tv/",
            false,
            false,
        ),
        // SiteEntry(id="reddit", category="Social")
        def(
            Platform::Reddit,
            "Reddit",
            "https://www.reddit.com/",
            false,
            false,
        ),
        // SiteEntry(id="bilibili", category="Video")
        def(
            Platform::Bilibili,
            "Bilibili",
            "https://www.bilibili.com/",
            false,
            false,
        ),
        // SiteEntry(id="pinterest", category="Social")
        def(
            Platform::Pinterest,
            "Pinterest",
            "https://www.pinterest.com/",
            false,
            false,
        ),
        // SiteEntry(id="okru", title="OK.ru", category="Video")
        def(Platform::OkRu, "OK.ru", "https://ok.ru/video", false, false),
        // SiteEntry(id="bandcamp", category="Music")
        def(
            Platform::Bandcamp,
            "Bandcamp",
            "https://bandcamp.com/",
            false,
            true,
        ),
        // SiteEntry(id="rumble", category="Video")
        def(
            Platform::Rumble,
            "Rumble",
            "https://rumble.com/",
            false,
            false,
        ),
        // SiteEntry(id="mixcloud", category="Music")
        def(
            Platform::Mixcloud,
            "Mixcloud",
            "https://www.mixcloud.com/",
            false,
            true,
        ),
        // SiteEntry(id="snackvideo", category="Short Video")
        def(
            Platform::SnackVideo,
            "SnackVideo",
            "https://www.snackvideo.com/",
            false,
            false,
        ),
        // SiteEntry(id="audiomack", category="Music")
        def(
            Platform::Audiomack,
            "Audiomack",
            "https://audiomack.com/",
            false,
            true,
        ),
        // SiteEntry(id="kick", category="Live")
        def(Platform::Kick, "Kick", "https://kick.com/", false, false),
        // SiteEntry(id="linkedin", title="LinkedIn Video", category="Social")
        def(
            Platform::LinkedIn,
            "LinkedIn Video",
            "https://www.linkedin.com/",
            false,
            false,
        ),
        // --- Platform variants with no Kotlin catalog entry -------------
        def(
            Platform::Snapchat,
            "Snapchat",
            "https://www.snapchat.com/",
            false,
            false,
        ),
        def(
            Platform::Tumblr,
            "Tumblr",
            "https://www.tumblr.com/",
            false,
            false,
        ),
        // Fallback for every other site. The Kotlin fallback display
        // title is "Web Media"; there is no single home page, so
        // `base_url` is empty.
        def(Platform::Generic, "Generic", "", false, false),
    ]
}

/// Every known site definition: one per [`Platform`] variant, with the
/// Kotlin-catalog sites first and in their original order.
///
/// Port of `SiteCatalog.featuredPlatforms` in `data/SiteCatalog.kt`
/// (see the module docs for how the Kotlin-only entries map).
pub fn catalog() -> Vec<SiteDefinition> {
    definitions()
}

/// The definition for `platform`.
///
/// Always succeeds: platforms with no dedicated catalog entry resolve
/// to the [`Platform::Generic`] definition. Comparison is by enum
/// discriminant, so this does not depend on `Platform` deriving
/// `PartialEq`.
pub fn site_for(platform: Platform) -> SiteDefinition {
    let wanted = std::mem::discriminant(&platform);
    let mut generic: Option<SiteDefinition> = None;
    for site in definitions() {
        if std::mem::discriminant(&site.platform) == wanted {
            return site;
        }
        if matches!(site.platform, Platform::Generic) {
            generic = Some(site);
        }
    }
    // Unreachable while `definitions()` contains a Generic entry (it
    // does, and a test below pins that), but never panic: fall back to
    // a freshly built Generic definition.
    generic.unwrap_or_else(|| def(Platform::Generic, "Generic", "", false, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All contract `Platform` variants, in contract order.
    fn all_platforms() -> Vec<Platform> {
        vec![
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
        ]
    }

    #[test]
    fn catalog_has_one_entry_per_platform() {
        let sites = catalog();
        assert_eq!(sites.len(), all_platforms().len());
        for platform in all_platforms() {
            let wanted = std::mem::discriminant(&platform);
            let count = sites
                .iter()
                .filter(|s| std::mem::discriminant(&s.platform) == wanted)
                .count();
            assert_eq!(count, 1, "platform should appear exactly once");
        }
    }

    #[test]
    fn catalog_preserves_kotlin_order_for_kotlin_sites() {
        let sites = catalog();
        // First entries follow SiteCatalog.featuredPlatforms order.
        assert!(matches!(sites[0].platform, Platform::YouTube));
        assert!(matches!(sites[1].platform, Platform::Instagram));
        assert!(matches!(sites[2].platform, Platform::Facebook));
        assert!(matches!(sites[3].platform, Platform::Twitter));
        assert!(matches!(sites[4].platform, Platform::TikTok));
        assert!(matches!(sites[5].platform, Platform::Vimeo));
        // Generic is the fallback and stays last.
        let last = sites.last().expect("catalog is non-empty");
        assert!(matches!(last.platform, Platform::Generic));
    }

    #[test]
    fn catalog_names_and_urls_match_kotlin_entries() {
        let youtube = site_for(Platform::YouTube);
        assert_eq!(youtube.name, "YouTube");
        assert_eq!(youtube.base_url, "https://www.youtube.com/");

        let twitter = site_for(Platform::Twitter);
        assert_eq!(twitter.name, "Twitter/X");
        assert_eq!(twitter.base_url, "https://x.com/");

        let facebook = site_for(Platform::Facebook);
        assert_eq!(facebook.base_url, "https://www.facebook.com/watch/");

        let soundcloud = site_for(Platform::SoundCloud);
        assert_eq!(soundcloud.base_url, "https://soundcloud.com/discover");

        let linkedin = site_for(Platform::LinkedIn);
        assert_eq!(linkedin.name, "LinkedIn Video");
        assert_eq!(linkedin.base_url, "https://www.linkedin.com/");

        // Wave-2 brands: names and URLs from the Kotlin entries.
        let okru = site_for(Platform::OkRu);
        assert_eq!(okru.name, "OK.ru");
        assert_eq!(okru.base_url, "https://ok.ru/video");

        let rumble = site_for(Platform::Rumble);
        assert_eq!(rumble.name, "Rumble");
        assert_eq!(rumble.base_url, "https://rumble.com/");

        let snack = site_for(Platform::SnackVideo);
        assert_eq!(snack.name, "SnackVideo");
        assert_eq!(snack.base_url, "https://www.snackvideo.com/");

        let audiomack = site_for(Platform::Audiomack);
        assert_eq!(audiomack.name, "Audiomack");
        assert_eq!(audiomack.base_url, "https://audiomack.com/");

        let kick = site_for(Platform::Kick);
        assert_eq!(kick.name, "Kick");
        assert_eq!(kick.base_url, "https://kick.com/");
    }

    #[test]
    fn non_generic_sites_have_https_base_urls_and_names() {
        for site in catalog() {
            if matches!(site.platform, Platform::Generic) {
                continue;
            }
            assert!(!site.name.is_empty());
            assert!(
                site.base_url.starts_with("https://"),
                "base_url for {} should be https",
                site.name
            );
        }
    }

    #[test]
    fn audio_focused_matches_kotlin_music_category() {
        assert!(site_for(Platform::SoundCloud).audio_focused);
        assert!(site_for(Platform::Bandcamp).audio_focused);
        assert!(site_for(Platform::Mixcloud).audio_focused);
        assert!(site_for(Platform::Audiomack).audio_focused);
        assert!(!site_for(Platform::YouTube).audio_focused);
        assert!(!site_for(Platform::TikTok).audio_focused);
        assert!(!site_for(Platform::Generic).audio_focused);
        // Exactly the four Music-category platforms.
        let count = catalog().iter().filter(|s| s.audio_focused).count();
        assert_eq!(count, 4);
    }

    #[test]
    fn supports_search_only_where_ytdlp_search_exists() {
        assert!(site_for(Platform::YouTube).supports_search);
        assert!(site_for(Platform::SoundCloud).supports_search);
        assert!(!site_for(Platform::Instagram).supports_search);
        assert!(!site_for(Platform::Vimeo).supports_search);
        assert!(!site_for(Platform::Generic).supports_search);
    }

    #[test]
    fn site_for_round_trips_every_platform() {
        for platform in all_platforms() {
            let wanted = std::mem::discriminant(&platform);
            let site = site_for(platform);
            assert_eq!(std::mem::discriminant(&site.platform), wanted);
            // The entry returned must be the catalog entry.
            let from_catalog = catalog()
                .into_iter()
                .find(|s| std::mem::discriminant(&s.platform) == wanted)
                .expect("every platform is in the catalog");
            assert_eq!(site.name, from_catalog.name);
            assert_eq!(site.base_url, from_catalog.base_url);
            assert_eq!(site.supports_search, from_catalog.supports_search);
            assert_eq!(site.audio_focused, from_catalog.audio_focused);
        }
    }

    #[test]
    fn generic_is_the_fallback_definition() {
        let generic = site_for(Platform::Generic);
        assert_eq!(generic.name, "Generic");
        assert_eq!(generic.base_url, "");
        assert!(!generic.supports_search);
        assert!(!generic.audio_focused);
    }
}
