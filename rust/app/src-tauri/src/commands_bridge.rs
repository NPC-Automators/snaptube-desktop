//! Browser-bridge Tauri commands.
//!
//! The Settings tab's "Browser Extension" screen from the Kotlin app
//! (`BrowserExtensionView` in `ui/settings/SettingsTabScreen.kt`,
//! backed by `engine/BrowserExtensionInstaller.kt` and
//! `engine/BrowserBridgeServer.kt`) reduced to the three commands
//! the contract names:
//!
//! * [`bridge_status`] — whether the localhost bridge the extension
//!   talks to is answering, and on which port. The Kotlin UI showed
//!   "Active on http://127.0.0.1:$bridgePort" when its
//!   `BrowserBridgeServer.boundPort` was positive and "Inactive"
//!   otherwise; here the bridge is served by the engine on the
//!   contract port (17420) and has no handle in `AppState`, so
//!   liveness is probed with a short TCP connect to 127.0.0.1:17420.
//! * [`supported_browsers`] — the browsers the extension can be
//!   installed into, mirroring the Kotlin `BrowserTargetStatus`
//!   rows: id, display name, family, whether the browser's config
//!   directory exists under the user's home, whether the native
//!   host manifest is already written, and where that manifest is.
//! * [`install_extension`] — the per-browser slice of the Kotlin
//!   `installAll`: plan the step with the engine
//!   (`extinstall::install_plan`), render the manifest JSON for the
//!   browser's family with the well-known extension id
//!   (`extinstall::native_host_manifest`), and write it into the
//!   browser's config directory under the user's home
//!   (`extinstall::write_manifest`, which creates the
//!   `NativeMessagingHosts` directory). The manifest points at the
//!   native host script in the app-data dir, exactly as in Kotlin
//!   (`<appDataDir>/snaptube-native-host.py`, or the `.bat` launcher
//!   on Windows). Writing the host script itself and registering
//!   the `snaptube://` scheme are startup/installer concerns, not
//!   this command's: the Kotlin installer wrote the script from a
//!   bundled resource the Tauri app does not carry.
//!
//! Every command is `async` and returns `Result<T, String>`,
//! mapping errors with `to_string()`, as the contract requires.

use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::time::timeout;

use snaptube_engine::bridge_model::DEFAULT_BRIDGE_PORT;
use snaptube_engine::extinstall::{
    install_plan, native_host_manifest, write_manifest, BrowserKind, InstallStep,
    DEFAULT_CHROMIUM_EXTENSION_ID, DEFAULT_FIREFOX_EXTENSION_ID,
};

/// Every browser the extension supports, in the Kotlin installer's
/// table order (Chromium family first, then Firefox family).
const ALL_BROWSERS: [BrowserKind; 7] = [
    BrowserKind::Brave,
    BrowserKind::Chrome,
    BrowserKind::Chromium,
    BrowserKind::Edge,
    BrowserKind::Vivaldi,
    BrowserKind::Firefox,
    BrowserKind::LibreWolf,
];

/// How long [`bridge_status`] waits for the bridge to accept a
/// connection before reporting it as not running. The bridge is on
/// loopback, so a live server answers effectively instantly.
const BRIDGE_PROBE_TIMEOUT: Duration = Duration::from_millis(300);

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

/// Return value of [`bridge_status`]: the contract's
/// `{running, port}` shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatus {
    /// Whether something (the app's bridge server) accepted a TCP
    /// connection on [`Self::port`].
    pub running: bool,
    /// The bridge port: the engine's default, 17420, which the
    /// extension probes first.
    pub port: u16,
}

/// One row of [`supported_browsers`], mirroring the Kotlin
/// `BrowserTargetStatus` (`{id, name, family, browserInstalled,
/// nativeHostInstalled, manifestPath}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserTargetInfo {
    /// Browser id as serialized by the engine (`"chrome"`,
    /// `"firefox"`, …) — the value the frontend passes back to
    /// [`install_extension`].
    pub id: BrowserKind,
    /// Display name (e.g. `"Google Chrome"`).
    pub name: String,
    /// Manifest family: `"chromium"` or `"firefox"`.
    pub family: String,
    /// Whether the browser's config directory exists under the
    /// user's home (the Kotlin `browserInstalled` heuristic).
    pub browser_installed: bool,
    /// Whether the native host manifest file is already written.
    pub native_host_installed: bool,
    /// Where the native host manifest lives (or will live) for
    /// this browser.
    pub manifest_path: String,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Parse the browser argument coming from JS.
///
/// Accepts the engine's serialized ids (`"chrome"`, `"librewolf"`,
/// …) and the display names (`"Google Chrome"`, `"Microsoft Edge"`,
/// …), case-insensitively and ignoring spaces, hyphens and
/// underscores, so the frontend may send either form.
fn parse_browser(raw: &str) -> Result<BrowserKind, String> {
    let key: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .collect();
    match key.as_str() {
        "brave" => Ok(BrowserKind::Brave),
        "chrome" | "googlechrome" => Ok(BrowserKind::Chrome),
        "chromium" => Ok(BrowserKind::Chromium),
        "edge" | "microsoftedge" | "msedge" => Ok(BrowserKind::Edge),
        "vivaldi" => Ok(BrowserKind::Vivaldi),
        "firefox" | "mozillafirefox" => Ok(BrowserKind::Firefox),
        "librewolf" => Ok(BrowserKind::LibreWolf),
        _ => Err(format!("unsupported browser: {}", raw.trim())),
    }
}

/// The manifest family string the Kotlin installer used:
/// `"firefox"` for Firefox/LibreWolf, `"chromium"` for the rest.
fn family_of(browser: BrowserKind) -> &'static str {
    if browser.is_firefox_family() {
        "firefox"
    } else {
        "chromium"
    }
}

/// The well-known extension id for the browser's family (the Kotlin
/// `CHROMIUM_EXTENSION_ID` / `FIREFOX_EXTENSION_ID` constants, via
/// the engine's defaults).
fn extension_id_for(browser: BrowserKind) -> &'static str {
    if browser.is_firefox_family() {
        DEFAULT_FIREFOX_EXTENSION_ID
    } else {
        DEFAULT_CHROMIUM_EXTENSION_ID
    }
}

/// The user's home directory: `$HOME`, or `%USERPROFILE%` on
/// Windows (same fallback the engine's planner uses).
fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// The native host launcher path for a home directory, as in
/// Kotlin: `<appDataDir>/snaptube-native-host.py`, or the `.bat`
/// launcher on Windows. `app_data_override` is the
/// `SNAPTUBE_APP_DATA_DIR` environment override Kotlin's
/// `AppPaths` honours; without it the app-data dir is
/// `~/.local/share/snaptube-desktop` (install-native-host.sh's
/// default) on Unix and `~/AppData/Local/SnaptubeDesktop` — the
/// dir the engine's Windows plan shares manifests in — on Windows.
fn native_host_path_for(home: &Path, windows: bool, app_data_override: Option<&Path>) -> PathBuf {
    let file_name = if windows {
        "snaptube-native-host.bat"
    } else {
        "snaptube-native-host.py"
    };
    if let Some(dir) = app_data_override {
        return dir.join(file_name);
    }
    if windows {
        home.join("AppData")
            .join("Local")
            .join("SnaptubeDesktop")
            .join(file_name)
    } else {
        home.join(".local")
            .join("share")
            .join("snaptube-desktop")
            .join(file_name)
    }
}

/// The native host launcher path on this machine.
fn native_host_path(home: &Path) -> PathBuf {
    let override_dir = env::var_os("SNAPTUBE_APP_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    native_host_path_for(home, cfg!(target_os = "windows"), override_dir.as_deref())
}

/// The browser's config directory, for the `browserInstalled`
/// heuristic. On Unix it is the parent of the manifest's
/// `NativeMessagingHosts` directory from the engine plan (e.g.
/// `~/.config/google-chrome`); on Windows the manifest lives in
/// the shared app-data dir instead, so the Kotlin installer's
/// per-browser `AppData` config bases are used.
fn browser_config_dir(browser: BrowserKind, home: &Path, manifest_path: &Path) -> PathBuf {
    if cfg!(target_os = "windows") {
        let relative = match browser {
            BrowserKind::Brave => "AppData/Local/BraveSoftware/Brave-Browser",
            BrowserKind::Chrome => "AppData/Local/Google/Chrome",
            BrowserKind::Chromium => "AppData/Local/Chromium",
            BrowserKind::Edge => "AppData/Local/Microsoft/Edge",
            BrowserKind::Vivaldi => "AppData/Local/Vivaldi",
            BrowserKind::Firefox => "AppData/Roaming/Mozilla/Firefox",
            BrowserKind::LibreWolf => "AppData/Local/LibreWolf",
        };
        home.join(relative)
    } else {
        manifest_path
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home.to_path_buf())
    }
}

/// Build the [`BrowserTargetInfo`] row for one planned step.
fn target_info(step: &InstallStep, home: &Path) -> BrowserTargetInfo {
    BrowserTargetInfo {
        id: step.browser,
        name: step.browser.display_name().to_string(),
        family: family_of(step.browser).to_string(),
        browser_installed: browser_config_dir(step.browser, home, &step.manifest_path).exists(),
        native_host_installed: step.manifest_path.is_file(),
        manifest_path: step.manifest_path.to_string_lossy().into_owned(),
    }
}

/// Probe the bridge port: `true` when a TCP connect to
/// 127.0.0.1:`port` succeeds within [`BRIDGE_PROBE_TIMEOUT`].
async fn probe_bridge(port: u16) -> bool {
    matches!(
        timeout(
            BRIDGE_PROBE_TIMEOUT,
            TcpStream::connect(("127.0.0.1", port))
        )
        .await,
        Ok(Ok(_))
    )
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// `bridge_status()` -> `{running, port}`.
///
/// Reports the contract bridge port (17420, from the engine's
/// bridge model) and whether the bridge server is accepting
/// connections on it right now.
#[tauri::command]
pub async fn bridge_status() -> Result<BridgeStatus, String> {
    Ok(BridgeStatus {
        running: probe_bridge(DEFAULT_BRIDGE_PORT).await,
        port: DEFAULT_BRIDGE_PORT,
    })
}

/// `supported_browsers()` — every browser the extension can be
/// installed into, with its install state.
///
/// The manifest paths come from the engine's install plan for the
/// full browser list, so they are by construction the same paths
/// [`install_extension`] writes to.
#[tauri::command]
pub async fn supported_browsers() -> Result<Vec<BrowserTargetInfo>, String> {
    let home = home_dir().unwrap_or_default();
    Ok(install_plan(&ALL_BROWSERS)
        .iter()
        .map(|step| target_info(step, &home))
        .collect())
}

/// `install_extension(browser)` — write the native host manifest
/// for one browser.
///
/// `browser` is a browser id or display name (see
/// [`parse_browser`]). The engine plans the step (manifest path
/// inside the browser's config directory under the user's home),
/// the manifest JSON is rendered for the browser's family with
/// its well-known extension id and the native host launcher in
/// the app-data dir, and `write_manifest` writes it, creating the
/// `NativeMessagingHosts` directory when needed. Returns the
/// executed plan step (`{browser, manifestPath, description}`).
/// The file write runs on a blocking thread so the UI thread is
/// never stalled on disk I/O.
#[tauri::command]
pub async fn install_extension(browser: String) -> Result<InstallStep, String> {
    let browser = parse_browser(&browser)?;
    let home =
        home_dir().ok_or_else(|| "could not determine the user home directory".to_string())?;

    let step = install_plan(&[browser])
        .into_iter()
        .next()
        .ok_or_else(|| format!("no install plan for {}", browser.display_name()))?;
    let json = native_host_manifest(browser, &native_host_path(&home), extension_id_for(browser));

    let write_step = step.clone();
    tauri::async_runtime::spawn_blocking(move || write_manifest(&write_step, &json))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    Ok(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_browser_accepts_ids_and_display_names() {
        assert_eq!(parse_browser("chrome"), Ok(BrowserKind::Chrome));
        assert_eq!(parse_browser("Google Chrome"), Ok(BrowserKind::Chrome));
        assert_eq!(parse_browser(" BRAVE "), Ok(BrowserKind::Brave));
        assert_eq!(parse_browser("chromium"), Ok(BrowserKind::Chromium));
        assert_eq!(parse_browser("Microsoft Edge"), Ok(BrowserKind::Edge));
        assert_eq!(parse_browser("edge"), Ok(BrowserKind::Edge));
        assert_eq!(parse_browser("Vivaldi"), Ok(BrowserKind::Vivaldi));
        assert_eq!(parse_browser("firefox"), Ok(BrowserKind::Firefox));
        assert_eq!(parse_browser("Mozilla Firefox"), Ok(BrowserKind::Firefox));
        assert_eq!(parse_browser("librewolf"), Ok(BrowserKind::LibreWolf));
        assert_eq!(parse_browser("LibreWolf"), Ok(BrowserKind::LibreWolf));
    }

    #[test]
    fn parse_browser_rejects_unknown_names() {
        assert!(parse_browser("safari").is_err());
        assert!(parse_browser("opera").is_err());
        assert!(parse_browser("").is_err());
    }

    #[test]
    fn family_and_extension_id_follow_browser_family() {
        assert_eq!(family_of(BrowserKind::Chrome), "chromium");
        assert_eq!(family_of(BrowserKind::Brave), "chromium");
        assert_eq!(family_of(BrowserKind::Firefox), "firefox");
        assert_eq!(family_of(BrowserKind::LibreWolf), "firefox");
        // The Kotlin BrowserExtensionInstaller constants.
        assert_eq!(
            extension_id_for(BrowserKind::Edge),
            "andlgganhnpeicjbpjclaonenjdjlipo"
        );
        assert_eq!(
            extension_id_for(BrowserKind::Firefox),
            "snaptube-desktop@snaptube.local"
        );
    }

    #[test]
    fn all_browsers_covers_kotlin_tables_in_order() {
        assert_eq!(ALL_BROWSERS.len(), 7);
        assert_eq!(ALL_BROWSERS[0], BrowserKind::Brave);
        assert_eq!(ALL_BROWSERS[6], BrowserKind::LibreWolf);
        let ids: Vec<String> = ALL_BROWSERS
            .iter()
            .map(|b| serde_json::to_string(b).expect("serialize browser"))
            .collect();
        assert_eq!(
            ids,
            vec![
                "\"brave\"",
                "\"chrome\"",
                "\"chromium\"",
                "\"edge\"",
                "\"vivaldi\"",
                "\"firefox\"",
                "\"librewolf\""
            ]
        );
    }

    #[test]
    fn bridge_status_serializes_contract_shape() {
        let status = BridgeStatus {
            running: true,
            port: DEFAULT_BRIDGE_PORT,
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["running"], true);
        assert_eq!(json["port"], 17420);
    }

    #[test]
    fn native_host_path_matches_kotlin_app_data_layout() {
        let home = Path::new("/home/u");
        assert_eq!(
            native_host_path_for(home, false, None),
            PathBuf::from("/home/u/.local/share/snaptube-desktop/snaptube-native-host.py")
        );
        assert_eq!(
            native_host_path_for(home, true, None),
            PathBuf::from("/home/u")
                .join("AppData")
                .join("Local")
                .join("SnaptubeDesktop")
                .join("snaptube-native-host.bat")
        );
        // SNAPTUBE_APP_DATA_DIR override wins, as in Kotlin AppPaths.
        assert_eq!(
            native_host_path_for(home, false, Some(Path::new("/data/snaptube"))),
            PathBuf::from("/data/snaptube/snaptube-native-host.py")
        );
    }

    #[test]
    fn config_dir_is_parent_of_native_messaging_hosts_dir() {
        let home = Path::new("/home/u");
        let manifest = Path::new(
            "/home/u/.config/google-chrome/NativeMessagingHosts/com.snaptube.desktop.json",
        );
        if cfg!(target_os = "windows") {
            // Windows uses the Kotlin AppData config bases instead.
            assert_eq!(
                browser_config_dir(BrowserKind::Chrome, home, manifest),
                home.join("AppData/Local/Google/Chrome")
            );
        } else {
            assert_eq!(
                browser_config_dir(BrowserKind::Chrome, home, manifest),
                PathBuf::from("/home/u/.config/google-chrome")
            );
        }
    }

    #[test]
    fn target_info_reports_uninstalled_browser_for_missing_home() {
        // A home that does not exist: nothing can be installed there.
        let home = Path::new("/nonexistent-snaptube-test-home");
        let steps = install_plan(&[BrowserKind::Chrome]);
        let info = target_info(&steps[0], home);
        assert_eq!(info.id, BrowserKind::Chrome);
        assert_eq!(info.name, "Google Chrome");
        assert_eq!(info.family, "chromium");
        assert!(!info.browser_installed);
        assert!(!info.native_host_installed);
        assert!(info.manifest_path.contains("com.snaptube.desktop"));

        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["id"], "chrome");
        assert_eq!(json["browserInstalled"], false);
        assert_eq!(json["nativeHostInstalled"], false);
    }

    #[test]
    fn install_step_for_firefox_renders_firefox_manifest() {
        // Mirrors install_extension's render step without writing:
        // the plan's manifest path plus the Firefox-family JSON.
        let browser = parse_browser("firefox").unwrap();
        let step = install_plan(&[browser]).into_iter().next().unwrap();
        let host = native_host_path_for(Path::new("/home/u"), false, None);
        let json = native_host_manifest(browser, &host, extension_id_for(browser));
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["name"], "com.snaptube.desktop");
        assert_eq!(
            value["allowed_extensions"],
            serde_json::json!(["snaptube-desktop@snaptube.local"])
        );
        assert!(step
            .manifest_path
            .to_string_lossy()
            .contains("com.snaptube.desktop"));
    }
}
