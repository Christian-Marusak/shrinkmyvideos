//! Verification of the new video and a safe swap with the original.
//!
//! The original is deleted only after the new video has passed every check and is in its final place.
//! On any error the original is left untouched.

use crate::encoder::output_ext;
use crate::probe::{probe, VideoInfo};
use crate::scanner::{ORIG_TAG, PART_TAG};
use crate::sys;
use crate::tools::Tools;
use std::fs;
use std::path::{Path, PathBuf};

/// The new video must be at most 90 % of the original's size, otherwise it is discarded.
pub const MAX_SIZE_RATIO: f64 = 0.9;
/// Largest allowed difference in duration between the new video and the original (seconds).
pub const MAX_DURATION_DIFF: f64 = 1.5;

/// Where the files belonging to one video will live.
#[derive(Clone, Debug)]
pub struct Plan {
    pub src: PathBuf,
    /// new video in progress: `name.hevcpart.mov`
    pub tmp: PathBuf,
    /// final location of the new video
    pub final_path: PathBuf,
    /// original set aside during the swap: `name.hevcorig.mov`
    pub backup: PathBuf,
    pub delete_original: bool,
}

impl Plan {
    pub fn new(src: &Path, delete_original: bool) -> Plan {
        let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let src_ext = src.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        let out_ext = output_ext(src);
        let final_name = if delete_original {
            format!("{stem}.{out_ext}")
        } else {
            // an existing copy is never overwritten: the next one is saved as `_HEVC_2`, `_HEVC_3`, …
            let first = format!("{stem}_HEVC.{out_ext}");
            if src.with_file_name(&first).exists() {
                (2..100)
                    .map(|n| format!("{stem}_HEVC_{n}.{out_ext}"))
                    .find(|name| !src.with_file_name(name).exists())
                    .unwrap_or(first)
            } else {
                first
            }
        };
        Plan {
            src: src.to_path_buf(),
            tmp: src.with_file_name(format!("{stem}{PART_TAG}.{out_ext}")),
            final_path: src.with_file_name(final_name),
            backup: src.with_file_name(format!("{stem}{ORIG_TAG}.{src_ext}")),
            delete_original,
        }
    }

    /// The target already exists and is not the original itself – the video is skipped.
    pub fn target_taken(&self) -> bool {
        self.final_path != self.src && self.final_path.exists()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Ok { in_bytes: u64, out_bytes: u64, deleted: bool },
    /// the new video is not at least 10 % smaller – discarded, the original stays
    NotSmaller { in_bytes: u64, out_bytes: u64 },
    /// `code`: ffmpeg_failed | verify_failed | source_missing | target_exists | swap_failed
    Error { code: &'static str, detail: String },
}

/// Tests only: simulates an application crash at the given point of the swap (no cleanup).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashPoint {
    /// the original is already set aside, the new video is not in place yet
    AfterBackupRename,
    /// the new video is in place, the set-aside original is not deleted yet
    AfterMove,
}

fn discard(tmp: &Path) {
    // Windows releases the file a moment after ffmpeg exits
    for _ in 0..20 {
        if !tmp.exists() || fs::remove_file(tmp).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Deletes the in-progress file (after an error or a stop).
pub fn discard_partial(plan: &Plan) {
    discard(&plan.tmp);
}

enum SwapError {
    Io(std::io::Error),
    TargetExists,
    SimulatedCrash,
}

impl From<std::io::Error> for SwapError {
    fn from(e: std::io::Error) -> Self {
        SwapError::Io(e)
    }
}

fn swap(plan: &Plan, moved: &mut bool, crash: Option<CrashPoint>) -> Result<(), SwapError> {
    if plan.delete_original {
        // safe order: set the original aside -> move the new video into its place -> only then delete the original
        fs::rename(&plan.src, &plan.backup)?;
        if crash == Some(CrashPoint::AfterBackupRename) {
            return Err(SwapError::SimulatedCrash);
        }
        if plan.final_path.exists() {
            return Err(SwapError::TargetExists);
        }
        fs::rename(&plan.tmp, &plan.final_path)?;
        *moved = true;
        if crash == Some(CrashPoint::AfterMove) {
            return Err(SwapError::SimulatedCrash);
        }
        fs::remove_file(&plan.backup)?;
    } else {
        if plan.final_path.exists() {
            return Err(SwapError::TargetExists);
        }
        fs::rename(&plan.tmp, &plan.final_path)?;
        *moved = true;
    }
    Ok(())
}

/// Puts the original back in place if the swap failed midway.
fn roll_back(plan: &Plan, moved: bool) {
    if plan.backup.exists() && !plan.src.exists() {
        let _ = fs::rename(&plan.backup, &plan.src);
    } else if plan.backup.exists() && moved && plan.final_path == plan.src {
        // the new video already sits in the original's place, but the set-aside original could not be deleted:
        // discard the new one and restore the original
        if fs::remove_file(&plan.final_path).is_ok() {
            let _ = fs::rename(&plan.backup, &plan.src);
        }
    }
    discard(&plan.tmp);
}

/// Verifies the new video and swaps it with the original (or saves it alongside as `_HEVC`).
pub fn finalize(
    tools: &Tools,
    plan: &Plan,
    src_info: &VideoInfo,
    ffmpeg_ok: bool,
    stderr_tail: &str,
    crash: Option<CrashPoint>,
) -> Outcome {
    // 1. ffmpeg exited without an error and the file exists
    if !ffmpeg_ok || !plan.tmp.exists() {
        discard(&plan.tmp);
        return Outcome::Error { code: "ffmpeg_failed", detail: stderr_tail.to_string() };
    }
    // 2. the new file is readable, is HEVC and the duration matches
    let verified = match probe(tools, &plan.tmp) {
        Some(new) => new.codec == "hevc" && (new.duration - src_info.duration).abs() <= MAX_DURATION_DIFF,
        None => false,
    };
    if !verified {
        discard(&plan.tmp);
        return Outcome::Error { code: "verify_failed", detail: String::new() };
    }
    let Ok(src_meta) = fs::metadata(&plan.src) else {
        discard(&plan.tmp);
        return Outcome::Error { code: "source_missing", detail: String::new() };
    };
    let in_bytes = src_meta.len();
    let created = src_meta.created().ok();
    let modified = src_meta.modified().ok();
    let out_bytes = fs::metadata(&plan.tmp).map(|m| m.len()).unwrap_or(0);
    // 3. at least 10 % smaller (already compressed videos from the internet grow when re-encoded)
    if out_bytes == 0 || out_bytes as f64 >= in_bytes as f64 * MAX_SIZE_RATIO {
        discard(&plan.tmp);
        return Outcome::NotSmaller { in_bytes, out_bytes };
    }
    // 4. swap
    let mut moved = false;
    match swap(plan, &mut moved, crash) {
        Ok(()) => {}
        Err(SwapError::SimulatedCrash) => {
            return Outcome::Error { code: "simulated_crash", detail: String::new() };
        }
        Err(SwapError::TargetExists) => {
            roll_back(plan, moved);
            return Outcome::Error { code: "target_exists", detail: plan.final_path.to_string_lossy().to_string() };
        }
        Err(SwapError::Io(e)) => {
            roll_back(plan, moved);
            return Outcome::Error { code: "swap_failed", detail: e.to_string() };
        }
    }
    // 5. original creation and modification dates (the swap cannot be undone, so an error here is no reason to fail)
    let _ = sys::set_times(&plan.final_path, created, modified);
    Outcome::Ok { in_bytes, out_bytes, deleted: plan.delete_original }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_names() {
        let p = Plan::new(Path::new("D:/a/P1000123.MOV"), true);
        assert_eq!(p.tmp, Path::new("D:/a/P1000123.hevcpart.MOV"));
        assert_eq!(p.final_path, Path::new("D:/a/P1000123.MOV"));
        assert_eq!(p.backup, Path::new("D:/a/P1000123.hevcorig.MOV"));

        let p = Plan::new(Path::new("D:/a/P1000123.MOV"), false);
        assert_eq!(p.final_path, Path::new("D:/a/P1000123_HEVC.MOV"));

        let p = Plan::new(Path::new("D:/a/00012.MTS"), true);
        assert_eq!(p.tmp, Path::new("D:/a/00012.hevcpart.mp4"));
        assert_eq!(p.final_path, Path::new("D:/a/00012.mp4"));
        assert_eq!(p.backup, Path::new("D:/a/00012.hevcorig.MTS"));

        let p = Plan::new(Path::new("D:/a/klip č1 (2).v2.mp4"), false);
        assert_eq!(p.final_path, Path::new("D:/a/klip č1 (2).v2_HEVC.mp4"));
    }
}
