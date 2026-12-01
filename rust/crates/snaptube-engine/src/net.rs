//! Shared HTTP client construction and Netscape cookie parsing.
//!
//! Port of the cookie handling the Kotlin app relied on: the original
//! (`data/SnaptubeDatabase.kt` settings, `engine/YtDlpService.kt`)
//! stored a single `cookiesFilePath` pointing at a Netscape-format
//! `cookies.txt` (exported from a browser, or synced from the browser
//! extension via `BrowserBridgeServer`) and handed that file to
//! yt-dlp. The engine's own HTTP calls — search suggestions,
//! thumbnails, feed helpers — need the same cookies in header form,
//! which is what this module provides:
//!
//! - [`http_client`] builds the one `reqwest::Client` configuration
//!   every engine call shares: user agent `SnaptubeDesktop/1.0`,
//!   a 20-second connect timeout and a 60-second total timeout, and —
//!   when a cookies file is supplied — a default `Cookie` header
//!   built by [`cookies_header`].
//! - [`cookies_header`] parses a Netscape `cookies.txt` and renders
//!   the `youtube.com` cookies it contains as a `Cookie` header value.
//!
//! The crate's `reqwest` dependency is built without its `cookies`
//! feature, so there is no cookie jar: the header is computed once,
//! up front, from the file on disk.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderMap, HeaderValue, COOKIE};

use crate::error::EngineResult;

/// User agent sent with every engine HTTP request.
const USER_AGENT: &str = "SnaptubeDesktop/1.0";

/// Time allowed to establish a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// Total time allowed for a whole request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Domain the cookie header is built for: a cookie is included when
/// its Netscape domain is `youtube.com` itself or a subdomain of it.
const COOKIE_DOMAIN: &str = "youtube.com";

/// Build the shared engine HTTP client.
///
/// `cookies_path`, when `Some`, points at a Netscape `cookies.txt`;
/// the YouTube cookies in it (see [`cookies_header`]) become the
/// client's default `Cookie` header. A missing, unreadable or
/// cookie-less file does not prevent the client from being built —
/// the request simply goes out without cookies, mirroring the Kotlin
/// behaviour of passing the cookies file to yt-dlp only as an
/// optional extra. Client-construction failures (TLS setup, invalid
/// header data) are returned as `EngineError::Http`.
pub fn http_client(cookies_path: Option<&Path>) -> EngineResult<reqwest::Client> {
    let mut headers = HeaderMap::new();
    if let Some(path) = cookies_path {
        if let Ok(Some(header)) = cookies_header(path) {
            if let Ok(value) = HeaderValue::from_str(&header) {
                headers.insert(COOKIE, value);
            }
        }
    }
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .default_headers(headers)
        .build()?;
    Ok(client)
}

/// Read a Netscape `cookies.txt` and build a `Cookie` header value
/// for `youtube.com`.
///
/// Returns `Ok(Some(header))` with the matching cookies joined as
/// `name=value; name=value` in file order, `Ok(None)` when the file
/// contains no (unexpired) YouTube cookies, and `Err` when the file
/// cannot be read. See [`parse_cookies_header`] for the exact
/// parsing rules.
pub fn cookies_header(path: &Path) -> EngineResult<Option<String>> {
    let text = std::fs::read_to_string(path)?;
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    Ok(parse_cookies_header(&text, now_secs))
}

/// Pure half of [`cookies_header`]: parse Netscape cookie-file text
/// and render the `youtube.com` cookies as a header value.
///
/// Format per line (tab-separated, seven fields):
/// `domain, include-subdomains, path, secure, expiry, name, value`.
/// The rules, following the Netscape spec and common browser-export
/// practice:
///
/// - Blank lines and `#` comment lines are skipped, except the
///   `#HttpOnly_` prefix curl/browser exports put on HttpOnly
///   cookies, which is stripped so the cookie itself is still read.
/// - Lines with fewer than seven tab-separated fields, or with an
///   empty cookie name, are skipped as malformed.
/// - A cookie matches when its domain — leading dot stripped,
///   compared case-insensitively — is `youtube.com` or ends with
///   `.youtube.com` (so `.youtube.com`, `www.youtube.com` and
///   `music.youtube.com` match, but `notyoutube.com` and
///   `youtube.com.evil.example` do not).
/// - Cookies whose expiry (field five, seconds since the epoch) is
///   in the past relative to `now_secs` are skipped; an expiry of
///   `0` (a session cookie) or an unparseable expiry never expires.
/// - The value is everything after the sixth tab, so values may
///   themselves contain `=` or further tabs.
///
/// Returns `None` when no cookie survives.
fn parse_cookies_header(text: &str, now_secs: u64) -> Option<String> {
    let mut pairs: Vec<String> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let line = if let Some(rest) = line.strip_prefix("#HttpOnly_") {
            rest
        } else if line.starts_with('#') || line.trim().is_empty() {
            continue;
        } else {
            line
        };

        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 7 {
            continue;
        }
        let domain = fields[0].trim().trim_start_matches('.').to_ascii_lowercase();
        if domain != COOKIE_DOMAIN && !domain.ends_with(".youtube.com") {
            continue;
        }
        if let Ok(expiry) = fields[4].trim().parse::<u64>() {
            if expiry != 0 && expiry <= now_secs {
                continue;
            }
        }
        let name = fields[5].trim();
        if name.is_empty() {
            continue;
        }
        let value = fields[6..].join("\t");
        pairs.push(format!("{name}={value}"));
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Fixed "now" for the pure parser tests: 2023-11-14T22:13:20Z.
    const NOW: u64 = 1_700_000_000;
    /// An expiry comfortably after [`NOW`].
    const FUTURE: u64 = 1_893_456_000;
    /// An expiry comfortably before [`NOW`].
    const PAST: u64 = 1_600_000_000;

    fn cookie_line(domain: &str, expiry: u64, name: &str, value: &str) -> String {
        format!("{domain}\tTRUE\t/\tFALSE\t{expiry}\t{name}\t{value}")
    }

    fn temp_cookies_file(test: &str, contents: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "snaptube-net-{test}-{}-cookies.txt",
            std::process::id()
        ));
        std::fs::write(&path, contents).unwrap();
        path
    }

    // -- parse_cookies_header: the main cases -------------------------

    #[test]
    fn parses_youtube_cookies_in_file_order() {
        let text = [
            cookie_line(".youtube.com", FUTURE, "SID", "abc123"),
            cookie_line(".youtube.com", FUTURE, "HSID", "def456"),
            cookie_line("www.youtube.com", FUTURE, "LOGIN_INFO", "xyz"),
        ]
        .join("\n");
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("SID=abc123; HSID=def456; LOGIN_INFO=xyz")
        );
    }

    #[test]
    fn excludes_non_youtube_domains() {
        let text = [
            cookie_line(".google.com", FUTURE, "NID", "google"),
            cookie_line(".youtube.com", FUTURE, "SID", "yt"),
            cookie_line("notyoutube.com", FUTURE, "FAKE", "no"),
            cookie_line("youtube.com.evil.example", FUTURE, "EVIL", "no"),
            cookie_line(".vimeo.com", FUTURE, "V", "no"),
        ]
        .join("\n");
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("SID=yt")
        );
    }

    #[test]
    fn matches_bare_and_subdomains_case_insensitively() {
        let text = [
            cookie_line("youtube.com", FUTURE, "A", "1"),
            cookie_line("MUSIC.YouTube.COM", FUTURE, "B", "2"),
            cookie_line(".www.youtube.com", FUTURE, "C", "3"),
        ]
        .join("\n");
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("A=1; B=2; C=3")
        );
    }

    #[test]
    fn returns_none_when_no_youtube_cookies() {
        let text = cookie_line(".google.com", FUTURE, "NID", "x");
        assert_eq!(parse_cookies_header(&text, NOW), None);
        assert_eq!(parse_cookies_header("", NOW), None);
    }

    #[test]
    fn skips_comments_blank_lines_and_header() {
        let text = format!(
            "# Netscape HTTP Cookie File\n\
             # https://curl.se/docs/http-cookies.html\n\
             \n\
             {}\n",
            cookie_line(".youtube.com", FUTURE, "SID", "abc")
        );
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("SID=abc")
        );
    }

    #[test]
    fn reads_http_only_prefixed_cookies() {
        let text = format!(
            "#HttpOnly_{}",
            cookie_line(".youtube.com", FUTURE, "SID", "secret")
        );
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("SID=secret")
        );
    }

    #[test]
    fn skips_expired_cookies_but_keeps_session_and_future_ones() {
        let text = [
            cookie_line(".youtube.com", PAST, "OLD", "gone"),
            cookie_line(".youtube.com", 0, "SESSION", "kept"),
            cookie_line(".youtube.com", FUTURE, "FRESH", "kept"),
        ]
        .join("\n");
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("SESSION=kept; FRESH=kept")
        );
    }

    #[test]
    fn keeps_cookie_with_unparseable_expiry() {
        let text = ".youtube.com\tTRUE\t/\tFALSE\tnever\tODD\tvalue";
        assert_eq!(
            parse_cookies_header(text, NOW).as_deref(),
            Some("ODD=value")
        );
    }

    #[test]
    fn skips_malformed_and_nameless_lines() {
        let text = [
            "not a cookie line at all".to_string(),
            ".youtube.com\tTRUE\t/".to_string(),
            cookie_line(".youtube.com", FUTURE, "", "nameless"),
            cookie_line(".youtube.com", FUTURE, "GOOD", "yes"),
        ]
        .join("\n");
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("GOOD=yes")
        );
    }

    #[test]
    fn preserves_equals_signs_and_empty_values() {
        let text = [
            cookie_line(".youtube.com", FUTURE, "TOKEN", "ab==cd="),
            cookie_line(".youtube.com", FUTURE, "EMPTY", ""),
        ]
        .join("\n");
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("TOKEN=ab==cd=; EMPTY=")
        );
    }

    #[test]
    fn handles_crlf_line_endings() {
        let text = format!(
            "{}\r\n{}\r\n",
            cookie_line(".youtube.com", FUTURE, "A", "1"),
            cookie_line(".youtube.com", FUTURE, "B", "2")
        );
        assert_eq!(
            parse_cookies_header(&text, NOW).as_deref(),
            Some("A=1; B=2")
        );
    }

    // -- cookies_header: the file-reading wrapper ---------------------

    #[test]
    fn cookies_header_reads_file_from_disk() {
        // Expiry 9999999999 (year 2286) stays valid whenever CI runs.
        let contents = [
            cookie_line(".youtube.com", 9_999_999_999, "SID", "from-disk"),
            cookie_line(".google.com", 9_999_999_999, "NID", "ignored"),
        ]
        .join("\n");
        let path = temp_cookies_file("reads", &contents);
        let result = cookies_header(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(result.unwrap().as_deref(), Some("SID=from-disk"));
    }

    #[test]
    fn cookies_header_none_for_file_without_youtube_cookies() {
        let path = temp_cookies_file(
            "none",
            &cookie_line(".example.com", 9_999_999_999, "X", "y"),
        );
        let result = cookies_header(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(result.unwrap(), None);
    }

    #[test]
    fn cookies_header_errors_for_missing_file() {
        let path = std::env::temp_dir().join(format!(
            "snaptube-net-missing-{}-cookies.txt",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        assert!(cookies_header(&path).is_err());
    }

    // -- http_client ---------------------------------------------------

    #[test]
    fn http_client_builds_without_cookies() {
        assert!(http_client(None).is_ok());
    }

    #[test]
    fn http_client_builds_with_cookies_file() {
        let path = temp_cookies_file(
            "client",
            &cookie_line(".youtube.com", 9_999_999_999, "SID", "abc"),
        );
        let result = http_client(Some(&path));
        let _ = std::fs::remove_file(&path);
        assert!(result.is_ok());
    }

    #[test]
    fn http_client_tolerates_missing_cookies_file() {
        let path = std::env::temp_dir().join(format!(
            "snaptube-net-client-missing-{}-cookies.txt",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        assert!(http_client(Some(&path)).is_ok());
    }
}
