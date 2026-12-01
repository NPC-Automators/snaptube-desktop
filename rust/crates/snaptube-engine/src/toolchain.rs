//! Location of the external tools the engine shells out to (yt-dlp,
//! ffmpeg, and `uv` as a yt-dlp provider), ported from
//! `ToolchainLocator.kt` in the Kotlin original.
//!
//! Search order, mirroring the Kotlin locator:
//! 1. a manual scan of every directory on `PATH` (no `which` crate),
//! 2. the directory containing the running executable (bundled tools),
//! 3. well-known per-user / system install locations (`~/.local/bin`,
//!    the `uv` tool directory, scoop / WinGet shims on Windows,
//!    Homebrew / `/usr/local/bin` / `/usr/bin` elsewhere).
//!
//! If no standalone yt-dlp is found but `uv` is, yt-dlp is run through
//! `uv tool run yt-dlp` (see [`ytdlp_command`]).
//!
//! Nothing here spawns a process or invokes a shell; callers turn a
//! [`CommandSpec`] into an argv array for `std::process::Command` /
//! `tokio::process::Command`.

use std::env;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Paths of the external tools, when found on this machine.
///
/// A `None` field means that tool was not located; callers decide
/// whether that is fatal (yt-dlp) or merely disables a feature
/// (ffmpeg post-processing).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPaths {
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub uv: Option<PathBuf>,
}

/// How to invoke a tool: the program to spawn plus any arguments that
/// must precede the caller's own arguments.
///
/// For a directly located yt-dlp `prefix_args` is empty; for the `uv`
/// fallback `program` is the `uv` binary and `prefix_args` is
/// `["tool", "run", "yt-dlp"]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandSpec {
    pub program: PathBuf,
    pub prefix_args: Vec<String>,
}

/// Locate yt-dlp, ffmpeg and uv on this machine.
///
/// Never fails: tools that are not found are reported as `None` in the
/// returned [`ToolPaths`].
pub fn locate() -> ToolPaths {
    let is_windows = cfg!(target_os = "windows");
    let home = home_dir();
    let local_app_data = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));

    let ytdlp = first_executable(ytdlp_candidates(
        resolve_on_path("yt-dlp"),
        home.as_deref(),
        exe_dir.as_deref(),
        local_app_data.as_deref(),
        is_windows,
    ));
    let ffmpeg = first_executable(ffmpeg_candidates(
        resolve_on_path("ffmpeg"),
        home.as_deref(),
        exe_dir.as_deref(),
        local_app_data.as_deref(),
        is_windows,
    ));
    let uv = first_executable(uv_candidates(
        resolve_on_path("uv"),
        home.as_deref(),
        exe_dir.as_deref(),
        is_windows,
    ));

    ToolPaths { ytdlp, ffmpeg, uv }
}

/// Build the command used to run yt-dlp from located tool paths.
///
/// Prefers a directly located yt-dlp binary (no prefix arguments);
/// falls back to `uv tool run yt-dlp` when only `uv` is available.
/// Returns `None` when neither is present.
pub fn ytdlp_command(paths: &ToolPaths) -> Option<CommandSpec> {
    if let Some(ytdlp) = &paths.ytdlp {
        return Some(CommandSpec {
            program: ytdlp.clone(),
            prefix_args: Vec::new(),
        });
    }
    if let Some(uv) = &paths.uv {
        return Some(CommandSpec {
            program: uv.clone(),
            prefix_args: vec!["tool".to_string(), "run".to_string(), "yt-dlp".to_string()],
        });
    }
    None
}

// ---------------------------------------------------------------------------
// Candidate lists (pure builders, so the search layout is unit-testable)
// ---------------------------------------------------------------------------

/// The user's home directory: `$HOME`, or `%USERPROFILE%` on Windows.
fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// File name for a tool on the target platform (`name.exe` on Windows).
fn exe_name(name: &str, is_windows: bool) -> String {
    if is_windows && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Ordered yt-dlp candidates, mirroring `findYtDlpCommand` in Kotlin.
fn ytdlp_candidates(
    path_hit: Option<PathBuf>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
    local_app_data: Option<&Path>,
    is_windows: bool,
) -> Vec<PathBuf> {
    let file = exe_name("yt-dlp", is_windows);
    let mut candidates = Vec::new();
    if let Some(hit) = path_hit {
        candidates.push(hit);
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(&file));
    }
    if is_windows {
        if let Some(home) = home {
            candidates.push(home.join(".local").join("bin").join(&file));
            candidates.push(home.join("scoop").join("shims").join(&file));
        }
        if let Some(local_app_data) = local_app_data {
            candidates.push(
                local_app_data
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join(&file),
            );
        }
    } else {
        if let Some(home) = home {
            candidates.push(home.join(".local").join("bin").join(&file));
            candidates.push(
                home.join(".local")
                    .join("share")
                    .join("uv")
                    .join("tools")
                    .join("yt-dlp")
                    .join("bin")
                    .join(&file),
            );
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin").join(&file));
        candidates.push(PathBuf::from("/usr/local/bin").join(&file));
        candidates.push(PathBuf::from("/usr/bin").join(&file));
    }
    candidates
}

/// Ordered ffmpeg candidates, mirroring `findFfmpegPath` in Kotlin.
fn ffmpeg_candidates(
    path_hit: Option<PathBuf>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
    local_app_data: Option<&Path>,
    is_windows: bool,
) -> Vec<PathBuf> {
    let file = exe_name("ffmpeg", is_windows);
    let mut candidates = Vec::new();
    if let Some(hit) = path_hit {
        candidates.push(hit);
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(&file));
    }
    if is_windows {
        if let Some(home) = home {
            candidates.push(home.join("scoop").join("shims").join(&file));
        }
        if let Some(local_app_data) = local_app_data {
            candidates.push(
                local_app_data
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join(&file),
            );
        }
        candidates.push(PathBuf::from(r"C:\ffmpeg\bin").join(&file));
    } else {
        candidates.push(PathBuf::from("/opt/homebrew/bin").join(&file));
        candidates.push(PathBuf::from("/usr/local/bin").join(&file));
        candidates.push(PathBuf::from("/usr/bin").join(&file));
    }
    candidates
}

/// Ordered `uv` candidates, mirroring the fallback search in Kotlin.
fn uv_candidates(
    path_hit: Option<PathBuf>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
    is_windows: bool,
) -> Vec<PathBuf> {
    let file = exe_name("uv", is_windows);
    let mut candidates = Vec::new();
    if let Some(hit) = path_hit {
        candidates.push(hit);
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(&file));
    }
    if is_windows {
        if let Some(home) = home {
            candidates.push(home.join(".local").join("bin").join(&file));
            candidates.push(home.join(".cargo").join("bin").join(&file));
        }
    } else {
        if let Some(home) = home {
            candidates.push(home.join(".local").join("bin").join(&file));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin").join(&file));
        candidates.push(PathBuf::from("/usr/local/bin").join(&file));
    }
    candidates
}

// ---------------------------------------------------------------------------
// Filesystem probing
// ---------------------------------------------------------------------------

/// Whether `path` is an existing file that can be executed.
///
/// On Unix this checks the executable permission bits; on Windows and
/// other platforms existence as a file is enough (the `.exe` suffix
/// carries the executability, as in the Kotlin `canExecute` check for
/// the shim paths it probes).
fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match path.metadata() {
            Ok(metadata) => metadata.permissions().mode() & 0o111 != 0,
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// First candidate accepted by `predicate`, preserving search order.
fn first_match(candidates: Vec<PathBuf>, predicate: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find(|candidate| predicate(candidate))
}

/// First candidate that is an executable file.
fn first_executable(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    first_match(candidates, is_executable_file)
}

/// Manual `which`-style scan of the directories on `PATH`.
fn resolve_on_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = env::split_paths(&path_var).collect();
    resolve_in_dirs(&dirs, name, cfg!(target_os = "windows"))
}

/// Pure core of the PATH scan: join `name` onto each directory in
/// order and return the first executable hit.
fn resolve_in_dirs(dirs: &[PathBuf], name: &str, is_windows: bool) -> Option<PathBuf> {
    let file = exe_name(name, is_windows);
    let candidates: Vec<PathBuf> = dirs
        .iter()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(&file))
        .collect();
    first_executable(candidates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(ytdlp: Option<&str>, ffmpeg: Option<&str>, uv: Option<&str>) -> ToolPaths {
        ToolPaths {
            ytdlp: ytdlp.map(PathBuf::from),
            ffmpeg: ffmpeg.map(PathBuf::from),
            uv: uv.map(PathBuf::from),
        }
    }

    #[test]
    fn ytdlp_command_prefers_direct_binary() {
        let spec = ytdlp_command(&paths(Some("/opt/bin/yt-dlp"), None, Some("/opt/bin/uv")))
            .expect("direct yt-dlp should produce a command");
        assert_eq!(spec.program, PathBuf::from("/opt/bin/yt-dlp"));
        assert!(spec.prefix_args.is_empty());
    }

    #[test]
    fn ytdlp_command_falls_back_to_uv_tool_run() {
        let spec = ytdlp_command(&paths(None, None, Some("/home/u/.local/bin/uv")))
            .expect("uv should provide yt-dlp");
        assert_eq!(spec.program, PathBuf::from("/home/u/.local/bin/uv"));
        assert_eq!(spec.prefix_args, vec!["tool", "run", "yt-dlp"]);
    }

    #[test]
    fn ytdlp_command_is_none_without_ytdlp_or_uv() {
        assert_eq!(
            ytdlp_command(&paths(None, Some("/usr/bin/ffmpeg"), None)),
            None
        );
        assert_eq!(ytdlp_command(&ToolPaths::default()), None);
    }

    #[test]
    fn exe_name_adds_extension_only_on_windows() {
        assert_eq!(exe_name("yt-dlp", false), "yt-dlp");
        assert_eq!(exe_name("yt-dlp", true), "yt-dlp.exe");
        assert_eq!(exe_name("yt-dlp.exe", true), "yt-dlp.exe");
    }

    #[test]
    fn unix_ytdlp_candidates_match_kotlin_order() {
        let home = Path::new("/home/u");
        let candidates = ytdlp_candidates(
            Some(PathBuf::from("/custom/bin/yt-dlp")),
            Some(home),
            None,
            None,
            false,
        );
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/custom/bin/yt-dlp"),
                PathBuf::from("/home/u/.local/bin/yt-dlp"),
                PathBuf::from("/home/u/.local/share/uv/tools/yt-dlp/bin/yt-dlp"),
                PathBuf::from("/opt/homebrew/bin/yt-dlp"),
                PathBuf::from("/usr/local/bin/yt-dlp"),
                PathBuf::from("/usr/bin/yt-dlp"),
            ]
        );
    }

    #[test]
    fn windows_ytdlp_candidates_include_scoop_and_winget() {
        let home = Path::new(r"C:\Users\u");
        let local_app_data = Path::new(r"C:\Users\u\AppData\Local");
        let candidates = ytdlp_candidates(None, Some(home), None, Some(local_app_data), true);
        assert_eq!(
            candidates,
            vec![
                PathBuf::from(r"C:\Users\u")
                    .join(".local")
                    .join("bin")
                    .join("yt-dlp.exe"),
                PathBuf::from(r"C:\Users\u")
                    .join("scoop")
                    .join("shims")
                    .join("yt-dlp.exe"),
                PathBuf::from(r"C:\Users\u\AppData\Local")
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join("yt-dlp.exe"),
            ]
        );
    }

    #[test]
    fn ffmpeg_and_uv_candidates_cover_known_locations() {
        let home = Path::new("/home/u");
        let ffmpeg = ffmpeg_candidates(None, Some(home), None, None, false);
        assert_eq!(
            ffmpeg,
            vec![
                PathBuf::from("/opt/homebrew/bin/ffmpeg"),
                PathBuf::from("/usr/local/bin/ffmpeg"),
                PathBuf::from("/usr/bin/ffmpeg"),
            ]
        );

        let uv = uv_candidates(None, Some(home), None, false);
        assert_eq!(
            uv,
            vec![
                PathBuf::from("/home/u/.local/bin/uv"),
                PathBuf::from("/opt/homebrew/bin/uv"),
                PathBuf::from("/usr/local/bin/uv"),
            ]
        );

        let uv_windows = uv_candidates(None, Some(Path::new(r"C:\Users\u")), None, true);
        assert!(uv_windows
            .iter()
            .any(|p| p.ends_with(Path::new(".cargo").join("bin").join("uv.exe"))));
    }

    #[test]
    fn exe_dir_candidate_comes_after_path_hit() {
        let candidates = ffmpeg_candidates(
            Some(PathBuf::from("/custom/ffmpeg")),
            None,
            Some(Path::new("/app")),
            None,
            false,
        );
        assert_eq!(candidates[0], PathBuf::from("/custom/ffmpeg"));
        assert_eq!(candidates[1], PathBuf::from("/app/ffmpeg"));
    }

    #[test]
    fn first_match_preserves_order_and_skips_rejected() {
        let candidates = vec![
            PathBuf::from("/missing/yt-dlp"),
            PathBuf::from("/found/yt-dlp"),
            PathBuf::from("/also-found/yt-dlp"),
        ];
        let found = first_match(candidates, |p| p != Path::new("/missing/yt-dlp"));
        assert_eq!(found, Some(PathBuf::from("/found/yt-dlp")));
    }

    #[test]
    fn resolve_in_dirs_finds_executable_file() {
        let dir = env::temp_dir().join(format!("snaptube-toolchain-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let tool = dir.join(exe_name("yt-dlp", cfg!(target_os = "windows")));
        std::fs::write(&tool, b"#!/bin/sh\n").expect("write fake tool");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))
                .expect("chmod fake tool");
        }

        let empty = PathBuf::from("/definitely/not/a/real/dir");
        let found = resolve_in_dirs(&[empty, dir.clone()], "yt-dlp", cfg!(target_os = "windows"));
        assert_eq!(found, Some(tool.clone()));

        let missing = resolve_in_dirs(
            std::slice::from_ref(&dir),
            "ffmpeg",
            cfg!(target_os = "windows"),
        );
        assert_eq!(missing, None);

        let _ = std::fs::remove_file(&tool);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn tool_paths_default_is_all_none() {
        let paths = ToolPaths::default();
        assert_eq!(paths.ytdlp, None);
        assert_eq!(paths.ffmpeg, None);
        assert_eq!(paths.uv, None);
    }
}
