//! Locating the bundled ffmpeg and ffprobe programs.

use crate::sys;
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn runs(program: &Path) -> bool {
    sys::command(program)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

impl Tools {
    /// Search order: the SHRINKMYVIDEOS_FFMPEG_DIR variable, the application folder (sidecar),
    /// its parent folder (tests), Homebrew on macOS, and finally the system PATH.
    pub fn locate() -> Result<Tools, String> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(dir) = std::env::var_os("SHRINKMYVIDEOS_FFMPEG_DIR") {
            dirs.push(PathBuf::from(dir));
        }
        if let Ok(me) = std::env::current_exe() {
            if let Some(dir) = me.parent() {
                dirs.push(dir.to_path_buf());
                if let Some(up) = dir.parent() {
                    dirs.push(up.to_path_buf());
                }
            }
        }
        // an app started from Finder does not see the shell's PATH, so Homebrew is looked up directly
        if cfg!(target_os = "macos") {
            dirs.push(PathBuf::from("/opt/homebrew/bin"));
            dirs.push(PathBuf::from("/usr/local/bin"));
        }
        for dir in dirs {
            let ffmpeg = dir.join(exe("ffmpeg"));
            let ffprobe = dir.join(exe("ffprobe"));
            if ffmpeg.is_file() && ffprobe.is_file() {
                return Ok(Tools { ffmpeg, ffprobe });
            }
        }
        let tools = Tools { ffmpeg: PathBuf::from(exe("ffmpeg")), ffprobe: PathBuf::from(exe("ffprobe")) };
        if runs(&tools.ffmpeg) && runs(&tools.ffprobe) {
            Ok(tools)
        } else {
            Err("ffmpeg_missing".to_string())
        }
    }
}
