//! Cookie-file handling for the Innertube layer.
//!
//! Ports `InnertubeClient.readCookieHeader` / `extractSapisid` and the
//! `PrefCookieSanitizer` rewrites (`removePrefParams` +
//! `clearCountrySetting`) from `YouTubeDataAdapter.kt`. The sanitizer runs
//! at the desktop's cookie-synthesis position — this header's construction
//! from the user's Netscape cookie file (K7-B9).

use std::collections::HashMap;

/// The one PREF entry the default remove-list drops (`app=m`, the mobile
/// app marker) — `PrefCookieSanitizer.DEFAULT_REMOVE_PREF_PARAM_LIST`.
const DEFAULT_REMOVE_PREF_PARAMS: [&str; 1] = ["app=m"];

/// Kotlin `String.substringBefore('=')`: the part before the first `=`,
/// or the whole string when there is none.
fn name_before_eq(entry: &str) -> &str {
    match entry.find('=') {
        Some(idx) => &entry[..idx],
        None => entry,
    }
}

/// Port of `PrefCookieSanitizer.removePrefParams` with its defaults
/// (remove-list `{"app=m"}`, enabled): drops every `&`-separated entry that
/// either equals a remove-list entry or whose name (the part before `=`)
/// is in the remove-list.
pub fn remove_pref_params(pref_value: &str) -> String {
    if pref_value.is_empty() {
        return pref_value.to_string();
    }
    pref_value
        .split('&')
        .filter(|entry| {
            !DEFAULT_REMOVE_PREF_PARAMS.contains(entry)
                && !DEFAULT_REMOVE_PREF_PARAMS.contains(&name_before_eq(entry))
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Port of `PrefCookieSanitizer.clearCountrySetting`: drops every
/// `&`-separated entry whose name is `gl`.
pub fn clear_country_setting(pref_value: &str) -> String {
    pref_value
        .split('&')
        .filter(|entry| name_before_eq(entry) != "gl")
        .collect::<Vec<_>>()
        .join("&")
}

/// Reads a Netscape cookies file into a `Cookie` header for YouTube hosts.
///
/// Lines are tab-separated with at least 7 fields; only domains containing
/// `youtube.com` or `google.com` are kept (name = field 5, value = field
/// 6). A `PREF` value passes through the sanitizer — `remove_pref_params`
/// first, then `clear_country_setting`, the Kotlin composition order. When
/// no `PREF` cookie is present, `PREF=app=desktop` is appended (the
/// `getYtbDesktopCookie()` behaviour). Returns `None` when the path is
/// blank, the file is missing/unreadable, or no usable pair was found.
pub fn read_cookie_header(cookies_path: &str) -> Option<String> {
    if cookies_path.trim().is_empty() {
        return None;
    }
    let text = std::fs::read_to_string(cookies_path).ok()?;
    let mut pairs: Vec<String> = Vec::new();
    let mut has_pref = false;
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 {
            continue;
        }
        let domain = parts[0].to_lowercase();
        if !domain.contains("youtube.com") && !domain.contains("google.com") {
            continue;
        }
        let name = parts[5];
        let mut value = parts[6].to_string();
        if name == "PREF" {
            has_pref = true;
            value = clear_country_setting(&remove_pref_params(&value));
        }
        pairs.push(format!("{name}={value}"));
    }
    if pairs.is_empty() {
        return None;
    }
    if !has_pref {
        pairs.push("PREF=app=desktop".to_string());
    }
    Some(pairs.join("; "))
}

/// `__Secure-3PAPISID` preferred, else `SAPISID` (InnertubeClient §2.2).
pub fn extract_sapisid(cookie_header: &str) -> Option<String> {
    let mut cookies: HashMap<String, String> = HashMap::new();
    for part in cookie_header.split(';') {
        // Kotlin: pairs with no '=' (or '=' at position 0) are skipped.
        let Some(idx) = part.find('=') else {
            continue;
        };
        if idx == 0 {
            continue;
        }
        let name = part[..idx].trim().to_string();
        let value = part[idx + 1..].trim().to_string();
        cookies.insert(name, value);
    }
    cookies
        .get("__Secure-3PAPISID")
        .or_else(|| cookies.get("SAPISID"))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp_cookies(name: &str, contents: &str) -> String {
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, contents).expect("write temp cookies file");
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn remove_pref_params_drops_app_m_entries() {
        assert_eq!(
            remove_pref_params("app=m&hl=en&f2=8000000"),
            "hl=en&f2=8000000"
        );
        assert_eq!(remove_pref_params("hl=en"), "hl=en");
        assert_eq!(remove_pref_params(""), "");
        // An entry whose *name* is in the remove list is dropped too, and
        // a merely similar entry (`app=m2`) is kept verbatim.
        assert_eq!(remove_pref_params("app=m2&hl=en"), "app=m2&hl=en");
    }

    #[test]
    fn clear_country_setting_drops_gl_entries() {
        assert_eq!(clear_country_setting("hl=en&gl=US&f1=1"), "hl=en&f1=1");
        assert_eq!(clear_country_setting("gl=US"), "");
        assert_eq!(clear_country_setting("hl=en"), "hl=en");
    }

    #[test]
    fn read_cookie_header_filters_domains_and_sanitises_pref() {
        let contents = concat!(
            "# Netscape HTTP Cookie File\n",
            "\n",
            ".youtube.com\tTRUE\t/\tFALSE\t0\tSID\tabc123\n",
            ".example.com\tTRUE\t/\tFALSE\t0\tNOPE\tzzz\n",
            ".google.com\tTRUE\t/\tFALSE\t0\tPREF\tapp=m&gl=US&hl=en\n",
            ".youtube.com\tTRUE\t/\tFALSE\t0\tSAPISID\tsap123\n",
            "short\tline\n",
        );
        let path = write_temp_cookies("snaptube_extract_cookies_a.txt", contents);
        let header = read_cookie_header(&path).expect("header");
        // example.com dropped by the domain filter; PREF sanitised in
        // Kotlin's order (remove app=m, then clear gl) leaving hl=en; a
        // PREF was present so no PREF=app=desktop is appended.
        assert_eq!(header, "SID=abc123; PREF=hl=en; SAPISID=sap123");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn read_cookie_header_appends_desktop_pref_when_absent() {
        let contents = ".youtube.com\tTRUE\t/\tFALSE\t0\tSID\tabc123\n";
        let path = write_temp_cookies("snaptube_extract_cookies_b.txt", contents);
        let header = read_cookie_header(&path).expect("header");
        assert_eq!(header, "SID=abc123; PREF=app=desktop");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn read_cookie_header_none_for_missing_or_blank_path() {
        assert_eq!(read_cookie_header(""), None);
        assert_eq!(read_cookie_header("   "), None);
        assert_eq!(
            read_cookie_header("/definitely/not/a/real/cookies.txt"),
            None
        );
    }

    #[test]
    fn read_cookie_header_none_when_no_usable_pairs() {
        let contents = ".example.com\tTRUE\t/\tFALSE\t0\tSID\tabc123\n";
        let path = write_temp_cookies("snaptube_extract_cookies_c.txt", contents);
        assert_eq!(read_cookie_header(&path), None);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn extract_sapisid_prefers_secure_3papisid() {
        assert_eq!(
            extract_sapisid("SAPISID=plain; __Secure-3PAPISID=secure"),
            Some("secure".to_string())
        );
        assert_eq!(
            extract_sapisid("__Secure-3PAPISID=secure; SAPISID=plain"),
            Some("secure".to_string())
        );
        assert_eq!(extract_sapisid("SAPISID=plain"), Some("plain".to_string()));
        assert_eq!(extract_sapisid("SID=abc"), None);
        assert_eq!(extract_sapisid(""), None);
    }
}
