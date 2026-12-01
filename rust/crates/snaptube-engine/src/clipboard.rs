//! Clipboard link monitor: a pure state machine deciding when
//! clipboard text is a *new* supported URL worth surfacing.
//!
//! Port of the Kotlin clipboard flow:
//! - `util/ClipboardHelper.kt` — `readText()` returns the system
//!   clipboard's string flavour, trimmed, or `""` when unavailable.
//!   Reading the OS clipboard itself is platform/app-layer work; this
//!   module only consumes the text such a reader produces.
//! - The ClipMonitor loop in `Main.kt` — polled every ~1.8 s while
//!   `settings.clipboardMonitor` is on: non-empty text that differs
//!   from `lastSeenClipboard` replaces it, and when the text
//!   `FormatUtils.looksLikeMediaUrl` (and normalises via
//!   `FormatUtils.normalizeUrl`) the normalised URL is raised as a
//!   banner.
//!
//! [`ClipboardMonitor::observe`] folds that loop body into one call:
//! feed it each polled clipboard text and it returns `Some(url)` —
//! the normalised URL — exactly once per distinct supported URL.
//! Detection and normalisation are delegated to `snaptube_core`'s
//! detect module (`classify_input` / `is_supported_url` /
//! `normalize_url`), so ad/tracker hosts, non-http(s) schemes and
//! free text never surface, exactly as in core.

use snaptube_core::detect::{classify_input, InputKind};

/// State of the clipboard monitor: the last clipboard text seen.
///
/// Mirrors the Kotlin `lastSeenClipboard` state held next to the
/// monitor loop in `Main.kt`. The stored value is the *raw* trimmed
/// clipboard text (as `ClipboardHelper.readText` returns it), not the
/// normalised URL — matching Kotlin, where re-copying the same URL in
/// a different textual form counts as a new observation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardMonitor {
    /// The last non-empty clipboard text observed, trimmed.
    /// Empty until the first non-empty observation, and after
    /// [`ClipboardMonitor::reset`].
    pub last_seen: String,
}

impl ClipboardMonitor {
    /// A fresh monitor that has seen nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe one polled clipboard text.
    ///
    /// Behaviour, mirroring the Kotlin loop:
    /// - Blank text (empty or whitespace-only, as an unavailable /
    ///   non-string clipboard yields `""` in `ClipboardHelper`) is
    ///   ignored: it returns `None` and leaves `last_seen` untouched,
    ///   so clearing the clipboard does not re-arm the previous URL.
    /// - Text identical to `last_seen` returns `None` — a URL is
    ///   surfaced only once, however many polls see it.
    /// - Any other text replaces `last_seen`. If it classifies as a
    ///   supported URL via core detect, the normalised URL (scheme
    ///   added, tracking parameters stripped) is returned; otherwise
    ///   `None` is returned, but the text is still remembered so it is
    ///   not re-examined on every poll.
    pub fn observe(&mut self, text: &str) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed == self.last_seen {
            return None;
        }
        self.last_seen = trimmed.to_string();
        match classify_input(trimmed) {
            InputKind::Url(url) => Some(url),
            InputKind::Search(_) => None,
        }
    }

    /// Forget the last seen text.
    ///
    /// After a reset the next observation is treated as new, so the
    /// same URL still sitting on the clipboard will be surfaced
    /// again — e.g. when the monitor is toggled off and back on.
    pub fn reset(&mut self) {
        self.last_seen.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_monitor_has_seen_nothing() {
        let monitor = ClipboardMonitor::new();
        assert_eq!(monitor.last_seen, "");
        assert_eq!(ClipboardMonitor::default(), monitor);
    }

    #[test]
    fn first_supported_url_is_returned_normalised() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("https://www.youtube.com/watch?v=abc123"),
            Some("https://www.youtube.com/watch?v=abc123".to_string())
        );
        assert_eq!(
            monitor.last_seen,
            "https://www.youtube.com/watch?v=abc123"
        );
    }

    #[test]
    fn bare_url_gets_scheme_and_loses_tracking_params() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("youtu.be/abc123?si=share&utm_source=app"),
            Some("https://youtu.be/abc123".to_string())
        );
        // last_seen keeps the raw (trimmed) text, as in Kotlin.
        assert_eq!(monitor.last_seen, "youtu.be/abc123?si=share&utm_source=app");
    }

    #[test]
    fn surrounding_whitespace_is_trimmed_before_comparing() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("  https://vimeo.com/12345 \n"),
            Some("https://vimeo.com/12345".to_string())
        );
        assert_eq!(monitor.last_seen, "https://vimeo.com/12345");
        // The same URL without padding is now a repeat.
        assert_eq!(monitor.observe("https://vimeo.com/12345"), None);
    }

    #[test]
    fn same_url_is_only_returned_once() {
        let mut monitor = ClipboardMonitor::new();
        let url = "https://www.tiktok.com/@user/video/1";
        assert_eq!(monitor.observe(url), Some(url.to_string()));
        assert_eq!(monitor.observe(url), None);
        assert_eq!(monitor.observe(url), None);
    }

    #[test]
    fn a_different_url_after_the_first_is_returned() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("https://youtu.be/first"),
            Some("https://youtu.be/first".to_string())
        );
        assert_eq!(
            monitor.observe("https://soundcloud.com/artist/track"),
            Some("https://soundcloud.com/artist/track".to_string())
        );
    }

    #[test]
    fn same_url_in_a_new_textual_form_counts_as_new() {
        // Kotlin parity: lastSeenClipboard stores the raw text, so a
        // re-copy spelled differently re-raises the banner.
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("youtube.com/watch?v=1"),
            Some("https://youtube.com/watch?v=1".to_string())
        );
        assert_eq!(
            monitor.observe("https://youtube.com/watch?v=1"),
            Some("https://youtube.com/watch?v=1".to_string())
        );
    }

    #[test]
    fn plain_text_returns_none_but_is_remembered() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(monitor.observe("arijit singh songs"), None);
        assert_eq!(monitor.last_seen, "arijit singh songs");
        assert_eq!(monitor.observe("arijit singh songs"), None);
        // A URL copied after plain text still surfaces.
        assert_eq!(
            monitor.observe("https://www.reddit.com/r/videos/comments/1"),
            Some("https://www.reddit.com/r/videos/comments/1".to_string())
        );
    }

    #[test]
    fn url_embedded_in_a_sentence_is_not_a_url() {
        // Core detect requires the whole input to be the URL, as did
        // FormatUtils.looksLikeMediaUrl on the whole clipboard text.
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("check this https://youtu.be/abc123 out"),
            None
        );
    }

    #[test]
    fn unsupported_and_blocked_urls_return_none() {
        let mut monitor = ClipboardMonitor::new();
        // Non-http(s) scheme.
        assert_eq!(monitor.observe("ftp://example.com/file.mp4"), None);
        // Ad/tracker host blocked by the Snaptube shield.
        assert_eq!(monitor.observe("https://doubleclick.net/ad"), None);
        // Not a domain at all.
        assert_eq!(monitor.observe("justoneword"), None);
    }

    #[test]
    fn generic_supported_domains_are_returned() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(
            monitor.observe("https://example.com/video.mp4"),
            Some("https://example.com/video.mp4".to_string())
        );
        assert_eq!(
            monitor.observe("instagram.com/reel/xyz"),
            Some("https://instagram.com/reel/xyz".to_string())
        );
    }

    #[test]
    fn blank_text_is_ignored_and_does_not_rearm_the_last_url() {
        let mut monitor = ClipboardMonitor::new();
        assert_eq!(monitor.observe(""), None);
        assert_eq!(monitor.observe("   \n\t "), None);
        assert_eq!(monitor.last_seen, "");

        let url = "https://youtu.be/abc123";
        assert_eq!(monitor.observe(url), Some(url.to_string()));
        // Clearing the clipboard must not make the same URL new again.
        assert_eq!(monitor.observe(""), None);
        assert_eq!(monitor.last_seen, url);
        assert_eq!(monitor.observe(url), None);
    }

    #[test]
    fn reset_forgets_the_last_seen_text() {
        let mut monitor = ClipboardMonitor::new();
        let url = "https://www.dailymotion.com/video/x1";
        assert_eq!(monitor.observe(url), Some(url.to_string()));
        assert_eq!(monitor.observe(url), None);

        monitor.reset();
        assert_eq!(monitor.last_seen, "");
        assert_eq!(monitor.observe(url), Some(url.to_string()));
    }

    #[test]
    fn reset_on_a_fresh_monitor_is_a_no_op() {
        let mut monitor = ClipboardMonitor::new();
        monitor.reset();
        assert_eq!(monitor, ClipboardMonitor::new());
        assert_eq!(
            monitor.observe("https://fb.watch/abc/"),
            Some("https://fb.watch/abc/".to_string())
        );
    }
}
