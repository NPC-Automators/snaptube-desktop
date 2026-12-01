//! Subscription persistence.
//!
//! Port of the subscription slice of the Kotlin `SnaptubeDatabase`
//! (`getSubscriptions`, `upsertSubscription`, `deleteSubscription`):
//! subscriptions are upserted by id, listed as a whole, and deleted by
//! id. The record shape follows the contract rather than the Kotlin
//! `SubscriptionEntry`: the URL field is `channel_url`, the display
//! name is `title`, and two bookkeeping fields the Kotlin table did
//! not have — `last_checked_at` and `last_seen_video_id` — support the
//! engine's `check_subscription` polling (see [`touch_checked`]).
//!
//! Expected schema (created by `schema::migrate`):
//!
//! ```sql
//! CREATE TABLE IF NOT EXISTS subscriptions (
//!     id TEXT PRIMARY KEY,
//!     channel_url TEXT NOT NULL,
//!     title TEXT NOT NULL,
//!     platform TEXT NOT NULL,
//!     last_checked_at INTEGER NOT NULL DEFAULT 0,
//!     last_seen_video_id TEXT
//! );
//! ```
//!
//! `platform` is stored as its serde lowercase name (`"youtube"`,
//! `"soundcloud"`, …), matching how `Platform` crosses the Tauri
//! boundary; unknown stored values decode as [`Platform::Generic`].

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use snaptube_core::Platform;

use crate::error::{DbError, DbResult};

/// A channel / creator subscription tracked for new-upload checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    /// Stable subscription id (primary key).
    pub id: String,
    /// URL of the channel / creator page being followed.
    pub channel_url: String,
    /// Display title of the channel.
    pub title: String,
    /// Platform the channel lives on.
    pub platform: Platform,
    /// Unix timestamp (seconds) of the last update check;
    /// `0` when the subscription has never been checked.
    pub last_checked_at: i64,
    /// Id of the newest item seen at the last check, if any.
    pub last_seen_video_id: Option<String>,
}

/// Serde lowercase name of a platform, as stored in the database.
fn platform_to_str(platform: Platform) -> &'static str {
    match platform {
        Platform::YouTube => "youtube",
        Platform::Instagram => "instagram",
        Platform::Facebook => "facebook",
        Platform::Twitter => "twitter",
        Platform::TikTok => "tiktok",
        Platform::Vimeo => "vimeo",
        Platform::Dailymotion => "dailymotion",
        Platform::SoundCloud => "soundcloud",
        Platform::Twitch => "twitch",
        Platform::Reddit => "reddit",
        Platform::Bilibili => "bilibili",
        Platform::Pinterest => "pinterest",
        Platform::Snapchat => "snapchat",
        Platform::LinkedIn => "linkedin",
        Platform::Tumblr => "tumblr",
        Platform::Mixcloud => "mixcloud",
        Platform::Bandcamp => "bandcamp",
        Platform::OkRu => "okru",
        Platform::Rumble => "rumble",
        Platform::SnackVideo => "snackvideo",
        Platform::Audiomack => "audiomack",
        Platform::Kick => "kick",
        Platform::Generic => "generic",
    }
}

/// Inverse of [`platform_to_str`]. Case-insensitive and tolerant of
/// the Kotlin display names (`"YouTube"`, `"Twitter/X"`, …); anything
/// unrecognised falls back to [`Platform::Generic`].
fn platform_from_str(value: &str) -> Platform {
    match value.trim().to_ascii_lowercase().as_str() {
        "youtube" => Platform::YouTube,
        "instagram" => Platform::Instagram,
        "facebook" => Platform::Facebook,
        "twitter" | "twitter/x" | "x" => Platform::Twitter,
        "tiktok" => Platform::TikTok,
        "vimeo" => Platform::Vimeo,
        "dailymotion" => Platform::Dailymotion,
        "soundcloud" => Platform::SoundCloud,
        "twitch" => Platform::Twitch,
        "reddit" => Platform::Reddit,
        "bilibili" => Platform::Bilibili,
        "pinterest" => Platform::Pinterest,
        "snapchat" => Platform::Snapchat,
        "linkedin" => Platform::LinkedIn,
        "tumblr" => Platform::Tumblr,
        "mixcloud" => Platform::Mixcloud,
        "bandcamp" => Platform::Bandcamp,
        "okru" | "ok.ru" | "ok" => Platform::OkRu,
        "rumble" => Platform::Rumble,
        "snackvideo" => Platform::SnackVideo,
        "audiomack" => Platform::Audiomack,
        "kick" => Platform::Kick,
        _ => Platform::Generic,
    }
}

fn row_to_subscription(row: &Row<'_>) -> rusqlite::Result<Subscription> {
    let platform: String = row.get("platform")?;
    Ok(Subscription {
        id: row.get("id")?,
        channel_url: row.get("channel_url")?,
        title: row.get("title")?,
        platform: platform_from_str(&platform),
        last_checked_at: row.get("last_checked_at")?,
        last_seen_video_id: row.get("last_seen_video_id")?,
    })
}

const COLUMNS: &str = "id, channel_url, title, platform, last_checked_at, last_seen_video_id";

/// Insert a subscription, replacing the mutable fields of any existing
/// row with the same id (the Kotlin `upsertSubscription` behaviour:
/// `INSERT … ON CONFLICT(id) DO UPDATE`).
pub fn add_subscription(conn: &Connection, sub: &Subscription) -> DbResult<()> {
    conn.execute(
        "INSERT INTO subscriptions (id, channel_url, title, platform, last_checked_at, last_seen_video_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
             channel_url = excluded.channel_url,
             title = excluded.title,
             platform = excluded.platform,
             last_checked_at = excluded.last_checked_at,
             last_seen_video_id = excluded.last_seen_video_id",
        params![
            sub.id,
            sub.channel_url,
            sub.title,
            platform_to_str(sub.platform),
            sub.last_checked_at,
            sub.last_seen_video_id,
        ],
    )?;
    Ok(())
}

/// Update an existing subscription in place.
///
/// Unlike [`add_subscription`] this never inserts: it returns
/// [`DbError::NotFound`] when no row has `sub.id`.
pub fn update_subscription(conn: &Connection, sub: &Subscription) -> DbResult<()> {
    let changed = conn.execute(
        "UPDATE subscriptions SET channel_url = ?2, title = ?3, platform = ?4,
             last_checked_at = ?5, last_seen_video_id = ?6
         WHERE id = ?1",
        params![
            sub.id,
            sub.channel_url,
            sub.title,
            platform_to_str(sub.platform),
            sub.last_checked_at,
            sub.last_seen_video_id,
        ],
    )?;
    if changed == 0 {
        return Err(DbError::NotFound(sub.id.clone()));
    }
    Ok(())
}

/// Fetch one subscription by id, or `None` when it does not exist.
pub fn get_subscription(conn: &Connection, id: &str) -> DbResult<Option<Subscription>> {
    let sub = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM subscriptions WHERE id = ?1"),
            params![id],
            row_to_subscription,
        )
        .optional()?;
    Ok(sub)
}

/// List all subscriptions, ordered by title (case-insensitive) so the
/// UI order is stable regardless of insertion order.
pub fn list_subscriptions(conn: &Connection) -> DbResult<Vec<Subscription>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM subscriptions ORDER BY title COLLATE NOCASE ASC, id ASC"
    ))?;
    let subs = stmt
        .query_map([], row_to_subscription)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(subs)
}

/// Delete a subscription by id (the Kotlin `deleteSubscription`).
/// Returns `true` when a row was actually removed.
pub fn remove_subscription(conn: &Connection, id: &str) -> DbResult<bool> {
    let changed = conn.execute("DELETE FROM subscriptions WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

/// Record that a subscription was checked at `checked_at` (Unix
/// seconds). When `last_seen_video_id` is `Some`, it becomes the new
/// newest-seen item id; when it is `None` (a check that found no
/// items) the previously stored id is kept.
///
/// Returns [`DbError::NotFound`] when no subscription has `id`.
pub fn touch_checked(
    conn: &Connection,
    id: &str,
    checked_at: i64,
    last_seen_video_id: Option<&str>,
) -> DbResult<()> {
    let changed = conn.execute(
        "UPDATE subscriptions SET last_checked_at = ?2,
             last_seen_video_id = COALESCE(?3, last_seen_video_id)
         WHERE id = ?1",
        params![id, checked_at, last_seen_video_id],
    )?;
    if changed == 0 {
        return Err(DbError::NotFound(id.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE subscriptions (
                id TEXT PRIMARY KEY,
                channel_url TEXT NOT NULL,
                title TEXT NOT NULL,
                platform TEXT NOT NULL,
                last_checked_at INTEGER NOT NULL DEFAULT 0,
                last_seen_video_id TEXT
            );",
        )
        .unwrap();
        conn
    }

    fn sample(id: &str, title: &str) -> Subscription {
        Subscription {
            id: id.to_string(),
            channel_url: format!("https://www.youtube.com/@{id}/videos"),
            title: title.to_string(),
            platform: Platform::YouTube,
            last_checked_at: 0,
            last_seen_video_id: None,
        }
    }

    #[test]
    fn add_and_get_round_trip() {
        let conn = test_conn();
        let mut sub = sample("sub_tseries", "T-Series");
        sub.last_seen_video_id = Some("vid-1".to_string());
        add_subscription(&conn, &sub).unwrap();
        assert_eq!(get_subscription(&conn, "sub_tseries").unwrap(), Some(sub));
    }

    #[test]
    fn get_missing_returns_none() {
        let conn = test_conn();
        assert_eq!(get_subscription(&conn, "nope").unwrap(), None);
    }

    #[test]
    fn add_upserts_on_conflict() {
        let conn = test_conn();
        add_subscription(&conn, &sample("sub_a", "Old Title")).unwrap();
        let mut renamed = sample("sub_a", "New Title");
        renamed.platform = Platform::Vimeo;
        renamed.channel_url = "https://vimeo.com/example".to_string();
        add_subscription(&conn, &renamed).unwrap();

        let subs = list_subscriptions(&conn).unwrap();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0], renamed);
    }

    #[test]
    fn list_is_ordered_by_title() {
        let conn = test_conn();
        add_subscription(&conn, &sample("sub_b", "beta")).unwrap();
        add_subscription(&conn, &sample("sub_a", "Alpha")).unwrap();
        add_subscription(&conn, &sample("sub_c", "Gamma")).unwrap();

        let titles: Vec<String> = list_subscriptions(&conn)
            .unwrap()
            .into_iter()
            .map(|s| s.title)
            .collect();
        assert_eq!(titles, vec!["Alpha", "beta", "Gamma"]);
    }

    #[test]
    fn remove_reports_whether_a_row_was_deleted() {
        let conn = test_conn();
        add_subscription(&conn, &sample("sub_a", "Alpha")).unwrap();
        assert!(remove_subscription(&conn, "sub_a").unwrap());
        assert!(!remove_subscription(&conn, "sub_a").unwrap());
        assert_eq!(get_subscription(&conn, "sub_a").unwrap(), None);
    }

    #[test]
    fn update_existing_and_missing() {
        let conn = test_conn();
        add_subscription(&conn, &sample("sub_a", "Alpha")).unwrap();
        let mut edited = sample("sub_a", "Alpha Renamed");
        edited.last_checked_at = 42;
        update_subscription(&conn, &edited).unwrap();
        assert_eq!(get_subscription(&conn, "sub_a").unwrap(), Some(edited));

        let err = update_subscription(&conn, &sample("ghost", "Ghost")).unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "ghost"));
    }

    #[test]
    fn touch_checked_updates_timestamp_and_seen_id() {
        let conn = test_conn();
        add_subscription(&conn, &sample("sub_a", "Alpha")).unwrap();

        touch_checked(&conn, "sub_a", 1_700_000_000, Some("vid-9")).unwrap();
        let sub = get_subscription(&conn, "sub_a").unwrap().unwrap();
        assert_eq!(sub.last_checked_at, 1_700_000_000);
        assert_eq!(sub.last_seen_video_id.as_deref(), Some("vid-9"));

        // A later check finding nothing keeps the seen id.
        touch_checked(&conn, "sub_a", 1_700_000_100, None).unwrap();
        let sub = get_subscription(&conn, "sub_a").unwrap().unwrap();
        assert_eq!(sub.last_checked_at, 1_700_000_100);
        assert_eq!(sub.last_seen_video_id.as_deref(), Some("vid-9"));
    }

    #[test]
    fn touch_checked_missing_is_not_found() {
        let conn = test_conn();
        let err = touch_checked(&conn, "ghost", 1, None).unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "ghost"));
    }

    #[test]
    fn platform_names_round_trip() {
        for platform in [
            Platform::YouTube,
            Platform::SoundCloud,
            Platform::Twitter,
            Platform::Dailymotion,
            Platform::Generic,
        ] {
            assert_eq!(platform_from_str(platform_to_str(platform)), platform);
        }
        // Kotlin display names are also accepted.
        assert_eq!(platform_from_str("YouTube"), Platform::YouTube);
        assert_eq!(platform_from_str("unknown-site"), Platform::Generic);
    }

    #[test]
    fn subscription_serializes_camel_case() {
        let sub = sample("sub_a", "Alpha");
        let json = serde_json::to_value(&sub).unwrap();
        assert_eq!(json["channelUrl"], "https://www.youtube.com/@sub_a/videos");
        assert_eq!(json["lastCheckedAt"], 0);
        assert_eq!(json["lastSeenVideoId"], serde_json::Value::Null);
        assert_eq!(json["platform"], "youtube");
    }
}
