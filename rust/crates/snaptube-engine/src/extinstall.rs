//! Browser-extension native-messaging host installation planning,
//! ported from `BrowserExtensionInstaller.kt` in the Kotlin original.
//!
//! This module is deliberately split into pure planning and one thin
//! writer:
//!
//! - [`native_host_manifest`] renders the per-browser native host
//!   manifest JSON (Chromium family: `allowed_origins`; Firefox
//!   family: `allowed_extensions`), exactly as the Kotlin
//!   `ChromiumNativeManifest` / `FirefoxNativeManifest` data classes.
//! - [`install_plan`] computes, for each requested browser, where its
//!   manifest file belongs on the current OS and what the step does.
//!   It touches nothing on disk.
//! - [`write_manifest`] is the only function here that writes: the
//!   app layer calls it with a planned step and the JSON produced by
//!   [`native_host_manifest`].
//!
//! OS-specific install locations, host name and extension ids mirror
//! the Kotlin installer (and `extension/install-native-host.sh`):
//!
//! - Linux: `NativeMessagingHosts` under each browser's config dir;
//!   Firefox/LibreWolf use their shared `native-messaging-hosts` dir.
//! - macOS: the same layout under `Library/Application Support`;
//!   Firefox uses `Library/Application Support/Mozilla`.
//! - Windows: the Kotlin installer writes one shared manifest per
//!   family into the app-data dir and points each browser's
//!   `HKCU\...\NativeMessagingHosts\com.snaptube.desktop` registry
//!   key at it. The plan therefore names the per-family manifest file
//!   under `%USERPROFILE%\AppData\Local\SnaptubeDesktop` and records
//!   the registry key in the step description; actually writing the
//!   registry is left to the app layer.
//!
//! Nothing here spawns a process or invokes a shell.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{EngineError, EngineResult};

/// Native messaging host name shared by every browser, as in Kotlin
/// (`BrowserExtensionInstaller.NATIVE_HOST_NAME`).
pub const NATIVE_HOST_NAME: &str = "com.snaptube.desktop";

/// Human-readable description embedded in every manifest, as in Kotlin.
pub const NATIVE_HOST_DESCRIPTION: &str = "Snaptube Desktop Browser Native Messaging Host";

/// Default Chromium extension id (`CHROMIUM_EXTENSION_ID` in Kotlin),
/// used when a caller passes an empty extension id for a
/// Chromium-family browser.
pub const DEFAULT_CHROMIUM_EXTENSION_ID: &str = "andlgganhnpeicjbpjclaonenjdjlipo";

/// Default Firefox extension id (`FIREFOX_EXTENSION_ID` in Kotlin),
/// used when a caller passes an empty extension id for a
/// Firefox-family browser.
pub const DEFAULT_FIREFOX_EXTENSION_ID: &str = "snaptube-desktop@snaptube.local";

/// A browser the Snaptube extension can be installed into.
///
/// The serde names are the Kotlin browser ids (`"chromium"`,
/// `"chrome"`, `"brave"`, `"edge"`, `"vivaldi"`, `"firefox"`,
/// `"librewolf"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BrowserKind {
    Chromium,
    Chrome,
    Brave,
    Edge,
    Vivaldi,
    Firefox,
    LibreWolf,
}

impl BrowserKind {
    /// Display name used by the Kotlin installer (e.g. `"Google Chrome"`).
    pub fn display_name(&self) -> &'static str {
        match self {
            BrowserKind::Chromium => "Chromium",
            BrowserKind::Chrome => "Google Chrome",
            BrowserKind::Brave => "Brave",
            BrowserKind::Edge => "Microsoft Edge",
            BrowserKind::Vivaldi => "Vivaldi",
            BrowserKind::Firefox => "Mozilla Firefox",
            BrowserKind::LibreWolf => "LibreWolf",
        }
    }

    /// Whether this browser uses the Firefox manifest flavour
    /// (`allowed_extensions`) rather than the Chromium flavour
    /// (`allowed_origins`). Matches the Kotlin `family` field:
    /// Firefox and LibreWolf are `"firefox"`, everything else is
    /// `"chromium"`.
    pub fn is_firefox_family(&self) -> bool {
        matches!(self, BrowserKind::Firefox | BrowserKind::LibreWolf)
    }
}

/// One planned installation step: write a native host manifest for
/// `browser` to `manifest_path`. `description` explains the step for
/// display in the UI/logs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallStep {
    pub browser: BrowserKind,
    pub manifest_path: PathBuf,
    pub description: String,
}

// ---------------------------------------------------------------------------
// Manifest JSON
// ---------------------------------------------------------------------------

/// Chromium-family native host manifest, mirroring the Kotlin
/// `ChromiumNativeManifest` field-for-field.
#[derive(Serialize)]
struct ChromiumNativeManifest<'a> {
    name: &'a str,
    description: &'a str,
    path: String,
    #[serde(rename = "type")]
    kind: &'a str,
    allowed_origins: Vec<String>,
}

/// Firefox-family native host manifest, mirroring the Kotlin
/// `FirefoxNativeManifest` field-for-field.
#[derive(Serialize)]
struct FirefoxNativeManifest<'a> {
    name: &'a str,
    description: &'a str,
    path: String,
    #[serde(rename = "type")]
    kind: &'a str,
    allowed_extensions: Vec<String>,
}

/// Render the native host manifest JSON for `browser`.
///
/// `host_path` is the native host executable/script the browser will
/// launch (the Kotlin installer's `snaptube-native-host.py`, or its
/// `.bat` launcher on Windows). `extension_id` is the id of the
/// installed extension: for Chromium-family browsers it becomes the
/// single `chrome-extension://<id>/` entry in `allowed_origins`; for
/// Firefox-family browsers it becomes the single entry in
/// `allowed_extensions`. An empty/blank `extension_id` falls back to
/// the well-known default id for the browser's family, as the Kotlin
/// installer always includes its built-in ids.
///
/// The output is pretty-printed JSON, matching the Kotlin
/// `Json { prettyPrint = true }` encoding.
pub fn native_host_manifest(browser: BrowserKind, host_path: &Path, extension_id: &str) -> String {
    let extension_id = extension_id.trim();
    let host = host_path.to_string_lossy().into_owned();
    if browser.is_firefox_family() {
        let id = if extension_id.is_empty() {
            DEFAULT_FIREFOX_EXTENSION_ID
        } else {
            extension_id
        };
        let manifest = FirefoxNativeManifest {
            name: NATIVE_HOST_NAME,
            description: NATIVE_HOST_DESCRIPTION,
            path: host,
            kind: "stdio",
            allowed_extensions: vec![id.to_string()],
        };
        serde_json::to_string_pretty(&manifest).unwrap_or_default()
    } else {
        let id = if extension_id.is_empty() {
            DEFAULT_CHROMIUM_EXTENSION_ID
        } else {
            extension_id
        };
        let manifest = ChromiumNativeManifest {
            name: NATIVE_HOST_NAME,
            description: NATIVE_HOST_DESCRIPTION,
            path: host,
            kind: "stdio",
            allowed_origins: vec![format!("chrome-extension://{id}/")],
        };
        serde_json::to_string_pretty(&manifest).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Install planning
// ---------------------------------------------------------------------------

/// Operating-system layout families, mirroring the Kotlin `HostOs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostOs {
    Linux,
    Mac,
    Windows,
}

/// The host OS for the platform this binary was compiled for.
fn current_os() -> HostOs {
    if cfg!(target_os = "windows") {
        HostOs::Windows
    } else if cfg!(target_os = "macos") {
        HostOs::Mac
    } else {
        HostOs::Linux
    }
}

/// The user's home directory: `$HOME`, or `%USERPROFILE%` on Windows.
fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// Per-browser install locations for one OS, mirroring the Kotlin
/// `BrowserTargetSpec` tables.
struct BrowserSpec {
    /// `NativeMessagingHosts` (or `native-messaging-hosts`) directory
    /// relative to the home directory. Empty on Windows, where the
    /// manifest lives in the app-data dir and is found via the
    /// registry instead.
    native_hosts_relative: &'static str,
    /// Windows registry key naming this browser's manifest. Empty on
    /// non-Windows layouts.
    windows_reg_key: &'static str,
}

fn browser_spec(browser: BrowserKind, os: HostOs) -> BrowserSpec {
    match os {
        HostOs::Linux => BrowserSpec {
            native_hosts_relative: match browser {
                BrowserKind::Brave => ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts",
                BrowserKind::Chrome => ".config/google-chrome/NativeMessagingHosts",
                BrowserKind::Chromium => ".config/chromium/NativeMessagingHosts",
                BrowserKind::Edge => ".config/microsoft-edge/NativeMessagingHosts",
                BrowserKind::Vivaldi => ".config/vivaldi/NativeMessagingHosts",
                BrowserKind::Firefox => ".mozilla/native-messaging-hosts",
                BrowserKind::LibreWolf => ".librewolf/native-messaging-hosts",
            },
            windows_reg_key: "",
        },
        HostOs::Mac => BrowserSpec {
            native_hosts_relative: match browser {
                BrowserKind::Brave => {
                    "Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts"
                }
                BrowserKind::Chrome => {
                    "Library/Application Support/Google/Chrome/NativeMessagingHosts"
                }
                BrowserKind::Chromium => {
                    "Library/Application Support/Chromium/NativeMessagingHosts"
                }
                BrowserKind::Edge => {
                    "Library/Application Support/Microsoft Edge/NativeMessagingHosts"
                }
                BrowserKind::Vivaldi => "Library/Application Support/Vivaldi/NativeMessagingHosts",
                BrowserKind::Firefox => "Library/Application Support/Mozilla/NativeMessagingHosts",
                // Not in the Kotlin macOS table; LibreWolf on macOS
                // keeps its own Application Support folder.
                BrowserKind::LibreWolf => {
                    "Library/Application Support/LibreWolf/NativeMessagingHosts"
                }
            },
            windows_reg_key: "",
        },
        HostOs::Windows => BrowserSpec {
            native_hosts_relative: "",
            windows_reg_key: match browser {
                BrowserKind::Brave => {
                    r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.snaptube.desktop"
                }
                BrowserKind::Chrome => {
                    r"HKCU\Software\Google\Chrome\NativeMessagingHosts\com.snaptube.desktop"
                }
                BrowserKind::Chromium => {
                    r"HKCU\Software\Chromium\NativeMessagingHosts\com.snaptube.desktop"
                }
                BrowserKind::Edge => {
                    r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.snaptube.desktop"
                }
                // Not in the Kotlin Windows table; follows the same
                // per-vendor NativeMessagingHosts pattern.
                BrowserKind::Vivaldi => {
                    r"HKCU\Software\Vivaldi\NativeMessagingHosts\com.snaptube.desktop"
                }
                BrowserKind::Firefox | BrowserKind::LibreWolf => {
                    r"HKCU\Software\Mozilla\NativeMessagingHosts\com.snaptube.desktop"
                }
            },
        },
    }
}

/// The manifest file name for a browser on Windows, where the Kotlin
/// installer shares one manifest per family in the app-data dir:
/// `com.snaptube.desktop.chromium.json` / `com.snaptube.desktop.firefox.json`.
fn windows_manifest_file_name(browser: BrowserKind) -> String {
    if browser.is_firefox_family() {
        format!("{NATIVE_HOST_NAME}.firefox.json")
    } else {
        format!("{NATIVE_HOST_NAME}.chromium.json")
    }
}

/// Plan the manifest path for one browser under `home` on `os`.
fn manifest_path(browser: BrowserKind, home: &Path, os: HostOs) -> PathBuf {
    let spec = browser_spec(browser, os);
    match os {
        HostOs::Windows => home
            .join("AppData")
            .join("Local")
            .join("SnaptubeDesktop")
            .join(windows_manifest_file_name(browser)),
        _ => home
            .join(spec.native_hosts_relative)
            .join(format!("{NATIVE_HOST_NAME}.json")),
    }
}

/// Human-readable description of one install step.
fn step_description(browser: BrowserKind, manifest_path: &Path, os: HostOs) -> String {
    match os {
        HostOs::Windows => format!(
            "Register {} for {} pointing at the native host manifest {}",
            browser_spec(browser, os).windows_reg_key,
            browser.display_name(),
            manifest_path.display()
        ),
        _ => format!(
            "Install the {} native host manifest for {} at {}",
            if browser.is_firefox_family() {
                "Firefox"
            } else {
                "Chromium"
            },
            browser.display_name(),
            manifest_path.display()
        ),
    }
}

/// Pure core of [`install_plan`]: plan against an explicit home
/// directory and OS layout so the tables are unit-testable.
///
/// Duplicate browsers are planned once, in first-seen order (the
/// Kotlin installer iterates its per-OS spec table, which lists each
/// browser exactly once).
fn install_plan_for(browsers: &[BrowserKind], home: &Path, os: HostOs) -> Vec<InstallStep> {
    let mut seen: Vec<BrowserKind> = Vec::new();
    let mut steps = Vec::new();
    for &browser in browsers {
        if seen.contains(&browser) {
            continue;
        }
        seen.push(browser);
        let path = manifest_path(browser, home, os);
        steps.push(InstallStep {
            browser,
            description: step_description(browser, &path, os),
            manifest_path: path,
        });
    }
    steps
}

/// Plan the native host manifest installation for `browsers` on this
/// machine.
///
/// Pure planning: this only computes paths (from the current OS and
/// the user's home directory) and descriptions — it creates no files
/// and writes no registry keys. The app layer executes a step by
/// rendering [`native_host_manifest`] and passing it to
/// [`write_manifest`]. When no home directory can be determined the
/// paths are relative to the current directory's notion of home
/// (an empty base), mirroring the Kotlin fallback of joining against
/// `user.home` unconditionally.
pub fn install_plan(browsers: &[BrowserKind]) -> Vec<InstallStep> {
    let home = home_dir().unwrap_or_default();
    install_plan_for(browsers, &home, current_os())
}

// ---------------------------------------------------------------------------
// Writing (app layer entry point)
// ---------------------------------------------------------------------------

/// Write a manifest `json` to the location named by `step`, creating
/// the parent `NativeMessagingHosts` directory when needed.
///
/// This is the only file-writing function in this module; the app
/// layer calls it once per step of [`install_plan`] with the output
/// of [`native_host_manifest`].
pub fn write_manifest(step: &InstallStep, json: &str) -> EngineResult<()> {
    if json.trim().is_empty() {
        return Err(EngineError::Invalid(
            "native host manifest JSON is empty".to_string(),
        ));
    }
    if let Some(parent) = step.manifest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(&step.manifest_path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> serde_json::Value {
        serde_json::from_str(json).expect("manifest should be valid JSON")
    }

    // -- native_host_manifest: Chromium family ----------------------

    #[test]
    fn chromium_manifest_matches_kotlin_shape() {
        let json = native_host_manifest(
            BrowserKind::Chrome,
            Path::new("/home/u/.local/share/snaptube-desktop/snaptube-native-host.py"),
            "andlgganhnpeicjbpjclaonenjdjlipo",
        );
        let value = parse(&json);
        assert_eq!(value["name"], "com.snaptube.desktop");
        assert_eq!(
            value["description"],
            "Snaptube Desktop Browser Native Messaging Host"
        );
        assert_eq!(
            value["path"],
            "/home/u/.local/share/snaptube-desktop/snaptube-native-host.py"
        );
        assert_eq!(value["type"], "stdio");
        assert_eq!(
            value["allowed_origins"],
            serde_json::json!(["chrome-extension://andlgganhnpeicjbpjclaonenjdjlipo/"])
        );
        assert!(value.get("allowed_extensions").is_none());
    }

    #[test]
    fn chromium_manifest_uses_given_extension_id_for_every_chromium_browser() {
        for browser in [
            BrowserKind::Chromium,
            BrowserKind::Chrome,
            BrowserKind::Brave,
            BrowserKind::Edge,
            BrowserKind::Vivaldi,
        ] {
            let value = parse(&native_host_manifest(
                browser,
                Path::new("/opt/host"),
                "customid123",
            ));
            assert_eq!(
                value["allowed_origins"],
                serde_json::json!(["chrome-extension://customid123/"]),
                "{browser:?}"
            );
        }
    }

    // -- native_host_manifest: Firefox family -----------------------

    #[test]
    fn firefox_manifest_matches_kotlin_shape() {
        let json = native_host_manifest(
            BrowserKind::Firefox,
            Path::new("/home/u/host.py"),
            "snaptube-desktop@snaptube.local",
        );
        let value = parse(&json);
        assert_eq!(value["name"], "com.snaptube.desktop");
        assert_eq!(value["path"], "/home/u/host.py");
        assert_eq!(value["type"], "stdio");
        assert_eq!(
            value["allowed_extensions"],
            serde_json::json!(["snaptube-desktop@snaptube.local"])
        );
        assert!(value.get("allowed_origins").is_none());
    }

    #[test]
    fn librewolf_uses_firefox_manifest_flavour() {
        let value = parse(&native_host_manifest(
            BrowserKind::LibreWolf,
            Path::new("/host"),
            "other@example.com",
        ));
        assert_eq!(
            value["allowed_extensions"],
            serde_json::json!(["other@example.com"])
        );
    }

    #[test]
    fn empty_extension_id_falls_back_to_family_default() {
        let chromium = parse(&native_host_manifest(
            BrowserKind::Brave,
            Path::new("/h"),
            "  ",
        ));
        assert_eq!(
            chromium["allowed_origins"],
            serde_json::json!(["chrome-extension://andlgganhnpeicjbpjclaonenjdjlipo/"])
        );
        let firefox = parse(&native_host_manifest(
            BrowserKind::Firefox,
            Path::new("/h"),
            "",
        ));
        assert_eq!(
            firefox["allowed_extensions"],
            serde_json::json!(["snaptube-desktop@snaptube.local"])
        );
    }

    #[test]
    fn browser_kind_serde_names_match_kotlin_ids() {
        assert_eq!(
            serde_json::to_string(&BrowserKind::LibreWolf).expect("serialize"),
            "\"librewolf\""
        );
        assert_eq!(
            serde_json::to_string(&BrowserKind::Chrome).expect("serialize"),
            "\"chrome\""
        );
        let parsed: BrowserKind = serde_json::from_str("\"firefox\"").expect("deserialize firefox");
        assert_eq!(parsed, BrowserKind::Firefox);
    }

    // -- install_plan ------------------------------------------------

    #[test]
    fn linux_plan_matches_kotlin_paths_for_all_browsers() {
        let home = Path::new("/home/u");
        let steps = install_plan_for(
            &[
                BrowserKind::Brave,
                BrowserKind::Chrome,
                BrowserKind::Chromium,
                BrowserKind::Edge,
                BrowserKind::Vivaldi,
                BrowserKind::Firefox,
                BrowserKind::LibreWolf,
            ],
            home,
            HostOs::Linux,
        );
        let paths: Vec<PathBuf> = steps.iter().map(|s| s.manifest_path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/u/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts/com.snaptube.desktop.json"),
                PathBuf::from("/home/u/.config/google-chrome/NativeMessagingHosts/com.snaptube.desktop.json"),
                PathBuf::from("/home/u/.config/chromium/NativeMessagingHosts/com.snaptube.desktop.json"),
                PathBuf::from("/home/u/.config/microsoft-edge/NativeMessagingHosts/com.snaptube.desktop.json"),
                PathBuf::from("/home/u/.config/vivaldi/NativeMessagingHosts/com.snaptube.desktop.json"),
                PathBuf::from("/home/u/.mozilla/native-messaging-hosts/com.snaptube.desktop.json"),
                PathBuf::from("/home/u/.librewolf/native-messaging-hosts/com.snaptube.desktop.json"),
            ]
        );
        assert!(steps
            .iter()
            .all(|s| s.description.contains(s.browser.display_name())));
    }

    #[test]
    fn mac_plan_uses_application_support_paths() {
        let home = Path::new("/Users/u");
        let steps = install_plan_for(
            &[BrowserKind::Chrome, BrowserKind::Firefox],
            home,
            HostOs::Mac,
        );
        assert_eq!(
            steps[0].manifest_path,
            PathBuf::from("/Users/u/Library/Application Support/Google/Chrome/NativeMessagingHosts/com.snaptube.desktop.json")
        );
        assert_eq!(
            steps[1].manifest_path,
            PathBuf::from("/Users/u/Library/Application Support/Mozilla/NativeMessagingHosts/com.snaptube.desktop.json")
        );
    }

    #[test]
    fn windows_plan_uses_per_family_manifest_and_names_registry_key() {
        let home = Path::new(r"C:\Users\u");
        let steps = install_plan_for(
            &[BrowserKind::Chrome, BrowserKind::Firefox],
            home,
            HostOs::Windows,
        );
        assert_eq!(
            steps[0].manifest_path,
            PathBuf::from(r"C:\Users\u")
                .join("AppData")
                .join("Local")
                .join("SnaptubeDesktop")
                .join("com.snaptube.desktop.chromium.json")
        );
        assert_eq!(
            steps[1].manifest_path.file_name().and_then(|n| n.to_str()),
            Some("com.snaptube.desktop.firefox.json")
        );
        assert!(steps[0]
            .description
            .contains(r"HKCU\Software\Google\Chrome\NativeMessagingHosts\com.snaptube.desktop"));
        assert!(steps[1]
            .description
            .contains(r"HKCU\Software\Mozilla\NativeMessagingHosts\com.snaptube.desktop"));
    }

    #[test]
    fn plan_dedupes_browsers_and_preserves_order() {
        let steps = install_plan_for(
            &[
                BrowserKind::Firefox,
                BrowserKind::Chrome,
                BrowserKind::Firefox,
                BrowserKind::Chrome,
            ],
            Path::new("/home/u"),
            HostOs::Linux,
        );
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].browser, BrowserKind::Firefox);
        assert_eq!(steps[1].browser, BrowserKind::Chrome);
    }

    #[test]
    fn plan_for_no_browsers_is_empty() {
        assert!(install_plan_for(&[], Path::new("/home/u"), HostOs::Linux).is_empty());
        assert!(install_plan(&[]).is_empty());
    }

    #[test]
    fn install_plan_smoke_uses_manifest_file_name() {
        let steps = install_plan(&[BrowserKind::Chrome]);
        assert_eq!(steps.len(), 1);
        let name = steps[0]
            .manifest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        assert!(name.contains("com.snaptube.desktop"), "got {name}");
        assert!(!steps[0].description.is_empty());
    }

    // -- write_manifest ----------------------------------------------

    #[test]
    fn write_manifest_creates_parent_dirs_and_writes_json() {
        let base = env::temp_dir().join(format!("snaptube-extinstall-test-{}", std::process::id()));
        let step = InstallStep {
            browser: BrowserKind::Chrome,
            manifest_path: base
                .join("NativeMessagingHosts")
                .join("com.snaptube.desktop.json"),
            description: "test step".to_string(),
        };
        let json = native_host_manifest(BrowserKind::Chrome, Path::new("/host"), "abc");
        write_manifest(&step, &json).expect("write should succeed");
        let read_back = fs::read_to_string(&step.manifest_path).expect("manifest exists");
        assert_eq!(read_back, json);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn write_manifest_rejects_empty_json() {
        let step = InstallStep {
            browser: BrowserKind::Firefox,
            manifest_path: PathBuf::from("/tmp/should-not-be-written.json"),
            description: "test step".to_string(),
        };
        assert!(write_manifest(&step, "  ").is_err());
    }
}
