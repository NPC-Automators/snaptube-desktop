//! YouTube feed categories and Music-tab shelves.
//!
//! Port of the feed logic in the Kotlin `DownloadTabScreen.kt`:
//! the YouTube sub-tab's category chips and `YtDlpService.fetchYouTubeFeed`
//! query mapping, and the Music sub-tab's shelves from
//! `YtDlpService.fetchMusicShelves`.
//!
//! This module is pure data: it owns the category list, the human-readable
//! label of each category, and the plain search phrase behind each
//! category / shelf. The `ytsearch<N>:` prefix and result limit are *not*
//! part of these phrases — the engine adds them when it turns a phrase
//! into a yt-dlp search (Kotlin embedded `ytsearch16:` for the feed and
//! `ytsearch10:` for music shelves directly in the query strings).

use serde::{Deserialize, Serialize};

/// A category chip on the YouTube sub-tab of the Download tab.
///
/// The Kotlin UI listed `"Trending", "Shorts", "Music", "Gaming",
/// "News", "Tech", "Bangla"`; the contract keeps the six searchable
/// categories below (there is no `Shorts` category).
///
/// Serialized with lowercase names (`"trending"`, `"music"`, …) so
/// values crossing the Tauri boundary match the other core enums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FeedCategory {
    Trending,
    Music,
    Gaming,
    News,
    Tech,
    Bangla,
}

impl FeedCategory {
    /// Human-readable chip label, exactly as shown in the Kotlin
    /// YouTube sub-tab (`categories` list in `DownloadTabScreen.kt`)
    /// and as passed to `YtDlpService.fetchYouTubeFeed` there.
    pub fn label(&self) -> &'static str {
        match self {
            FeedCategory::Trending => "Trending",
            FeedCategory::Music => "Music",
            FeedCategory::Gaming => "Gaming",
            FeedCategory::News => "News",
            FeedCategory::Tech => "Tech",
            FeedCategory::Bangla => "Bangla",
        }
    }
}

/// The plain YouTube search phrase for a feed category.
///
/// Ported verbatim (minus the `ytsearch16:` prefix) from the `when`
/// in Kotlin `fetchYouTubeFeed`:
///
/// - Trending: `"trending music video 2026"`
/// - Music: `"new hit songs 2026 official music video"`
/// - Gaming: `"gaming highlights walkthrough 2026"`
/// - News: `"world news live today"`
/// - Tech: `"tech review programming 2026"`
/// - Bangla: `"bangla new song natok 2026"`
///
/// The Kotlin fallback for an unknown category
/// (`"popular music videos 2026"`) has no counterpart here: the enum
/// is exhaustive, so every category has its own phrase.
pub fn search_query_for(category: FeedCategory) -> &'static str {
    match category {
        FeedCategory::Trending => "trending music video 2026",
        FeedCategory::Music => "new hit songs 2026 official music video",
        FeedCategory::Gaming => "gaming highlights walkthrough 2026",
        FeedCategory::News => "world news live today",
        FeedCategory::Tech => "tech review programming 2026",
        FeedCategory::Bangla => "bangla new song natok 2026",
    }
}

/// One shelf (titled row) on the Music sub-tab.
///
/// This is the static definition of a shelf — its display `title` and
/// the plain search `query` that fills it. It is distinct from the
/// Kotlin `MusicShelf` data class, which paired a title with the
/// already-fetched `items`; here the fetched items are produced by the
/// engine (`music_shelf_items`) from `query`, so core stays I/O-free.
///
/// All fields are compile-time constants, so definitions are cheap to
/// construct and `Copy`, like `SiteDefinition` in `site.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MusicShelf {
    /// Display title of the shelf, as shown in the Kotlin Music tab.
    pub title: &'static str,
    /// Plain YouTube search phrase that fills the shelf (no
    /// `ytsearch<N>:` prefix; the engine adds it).
    pub query: &'static str,
}

/// The Music sub-tab shelves, in display order.
///
/// Ported from the `queries` list in Kotlin `fetchMusicShelves`,
/// with each query stripped of its `ytsearch10:` prefix:
///
/// 1. Trending Music — `"top trending songs 2026 official audio"`
/// 2. Bollywood & Indian Hits — `"arijit singh bollywood romantic songs"`
/// 3. Bangla Favorites — `"bangla hit songs acoustic"`
/// 4. Chill & Lo-Fi Beats — `"lofi chill beats mix"`
pub fn music_shelves() -> Vec<MusicShelf> {
    vec![
        MusicShelf {
            title: "Trending Music",
            query: "top trending songs 2026 official audio",
        },
        MusicShelf {
            title: "Bollywood & Indian Hits",
            query: "arijit singh bollywood romantic songs",
        },
        MusicShelf {
            title: "Bangla Favorites",
            query: "bangla hit songs acoustic",
        },
        MusicShelf {
            title: "Chill & Lo-Fi Beats",
            query: "lofi chill beats mix",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every variant, for tests that sweep the whole enum.
    const ALL: [FeedCategory; 6] = [
        FeedCategory::Trending,
        FeedCategory::Music,
        FeedCategory::Gaming,
        FeedCategory::News,
        FeedCategory::Tech,
        FeedCategory::Bangla,
    ];

    #[test]
    fn labels_match_kotlin_youtube_tab_categories() {
        assert_eq!(FeedCategory::Trending.label(), "Trending");
        assert_eq!(FeedCategory::Music.label(), "Music");
        assert_eq!(FeedCategory::Gaming.label(), "Gaming");
        assert_eq!(FeedCategory::News.label(), "News");
        assert_eq!(FeedCategory::Tech.label(), "Tech");
        assert_eq!(FeedCategory::Bangla.label(), "Bangla");
    }

    #[test]
    fn labels_are_non_empty_and_unique() {
        for (i, category) in ALL.iter().enumerate() {
            assert!(!category.label().is_empty());
            for other in &ALL[i + 1..] {
                assert_ne!(category.label(), other.label());
            }
        }
    }

    #[test]
    fn search_queries_match_kotlin_fetch_youtube_feed() {
        // The phrases after the `ytsearch16:` prefix in the Kotlin
        // `fetchYouTubeFeed` mapping.
        assert_eq!(
            search_query_for(FeedCategory::Trending),
            "trending music video 2026"
        );
        assert_eq!(
            search_query_for(FeedCategory::Music),
            "new hit songs 2026 official music video"
        );
        assert_eq!(
            search_query_for(FeedCategory::Gaming),
            "gaming highlights walkthrough 2026"
        );
        assert_eq!(
            search_query_for(FeedCategory::News),
            "world news live today"
        );
        assert_eq!(
            search_query_for(FeedCategory::Tech),
            "tech review programming 2026"
        );
        assert_eq!(
            search_query_for(FeedCategory::Bangla),
            "bangla new song natok 2026"
        );
    }

    #[test]
    fn search_queries_are_plain_phrases_and_unique() {
        for (i, category) in ALL.iter().enumerate() {
            let query = search_query_for(*category);
            assert!(!query.is_empty());
            // The ytsearch prefix / limit is the engine's job, not core's.
            assert!(
                !query.contains("ytsearch"),
                "query {query:?} carries a ytsearch prefix"
            );
            assert_eq!(query, query.trim());
            for other in &ALL[i + 1..] {
                assert_ne!(query, search_query_for(*other));
            }
        }
    }

    #[test]
    fn categories_serialize_to_lowercase_names() {
        let cases = [
            (FeedCategory::Trending, "\"trending\""),
            (FeedCategory::Music, "\"music\""),
            (FeedCategory::Gaming, "\"gaming\""),
            (FeedCategory::News, "\"news\""),
            (FeedCategory::Tech, "\"tech\""),
            (FeedCategory::Bangla, "\"bangla\""),
        ];
        for (category, json) in cases {
            assert_eq!(serde_json::to_string(&category).unwrap(), json);
            let back: FeedCategory = serde_json::from_str(json).unwrap();
            assert_eq!(back, category);
        }
    }

    #[test]
    fn categories_round_trip_through_serde() {
        for category in ALL {
            let json = serde_json::to_string(&category).unwrap();
            let parsed: FeedCategory = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, category);
        }
    }

    #[test]
    fn music_shelves_match_kotlin_fetch_music_shelves() {
        let shelves = music_shelves();
        assert_eq!(shelves.len(), 4);
        assert_eq!(
            shelves[0],
            MusicShelf {
                title: "Trending Music",
                query: "top trending songs 2026 official audio",
            }
        );
        assert_eq!(
            shelves[1],
            MusicShelf {
                title: "Bollywood & Indian Hits",
                query: "arijit singh bollywood romantic songs",
            }
        );
        assert_eq!(
            shelves[2],
            MusicShelf {
                title: "Bangla Favorites",
                query: "bangla hit songs acoustic",
            }
        );
        assert_eq!(
            shelves[3],
            MusicShelf {
                title: "Chill & Lo-Fi Beats",
                query: "lofi chill beats mix",
            }
        );
    }

    #[test]
    fn music_shelf_titles_and_queries_are_unique_and_plain() {
        let shelves = music_shelves();
        for (i, shelf) in shelves.iter().enumerate() {
            assert!(!shelf.title.is_empty());
            assert!(!shelf.query.is_empty());
            assert!(
                !shelf.query.contains("ytsearch"),
                "shelf query {:?} carries a ytsearch prefix",
                shelf.query
            );
            for other in &shelves[i + 1..] {
                assert_ne!(shelf.title, other.title);
                assert_ne!(shelf.query, other.query);
            }
        }
    }

    #[test]
    fn music_shelves_are_stable_across_calls() {
        assert_eq!(music_shelves(), music_shelves());
    }
}
