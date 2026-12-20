//! Finding videos in folders. Skips system and cache folders.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;
use walkdir::WalkDir;

pub const VIDEO_EXT: [&str; 10] = ["mp4", "mov", "mts", "m2ts", "avi", "mkv", "m4v", "mpg", "mpeg", "wmv"];
/// New video in progress: `name.hevcpart.mov`
pub const PART_TAG: &str = ".hevcpart";
/// Original set aside during the swap: `name.hevcorig.mov`
pub const ORIG_TAG: &str = ".hevcorig";

const SYSTEM_DIRS: [&str; 5] =
    ["$recycle.bin", "system volume information", ".trashes", ".spotlight-v100", ".fseventsd"];
const CACHE_DIR_ENDINGS: [&str; 7] = [
    "adobe premiere pro video previews",
    "adobe premiere pro audio previews",
    "adobe premiere pro auto-save",
    "media cache files",
    "media cache",
    "peak files",
    ".prv",
];

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

#[derive(Default, Debug)]
pub struct ScanResult {
    pub videos: Vec<FileEntry>,
    /// unfinished files from an interrupted run
    pub parts: Vec<PathBuf>,
    /// set-aside originals from an interrupted run
    pub origs: Vec<PathBuf>,
    /// all files found (lowercased) – used to tell whether an _HEVC copy already exists
    pub all_lower: HashSet<String>,
}

pub fn excluded_dir(name: &str) -> bool {
    let lower = name.to_lowercase();
    SYSTEM_DIRS.contains(&lower.as_str()) || CACHE_DIR_ENDINGS.iter().any(|end| lower.ends_with(end))
}

pub fn excluded_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    name.starts_with("._") || lower.starts_with("rendered - ") || lower.ends_with(".prv")
}

pub fn is_video_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXT.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Walks the folders. `on_found` receives the running count of videos found.
pub fn scan(roots: &[PathBuf], cancel: &AtomicBool, on_found: &dyn Fn(usize)) -> ScanResult {
    let mut result = ScanResult::default();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        let walker = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.depth() > 0 && e.file_type().is_dir() && excluded_dir(&name))
        });
        for entry in walker {
            if cancel.load(Ordering::Relaxed) {
                return result;
            }
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if excluded_file(&name) {
                continue;
            }
            let path = entry.path().to_path_buf();
            if !seen.insert(path.clone()) {
                continue;
            }
            result.all_lower.insert(path.to_string_lossy().to_lowercase());
            let lower = name.to_lowercase();
            if lower.contains(ORIG_TAG) {
                result.origs.push(path);
            } else if lower.contains(PART_TAG) {
                result.parts.push(path);
            } else if is_video_ext(&path) {
                let Ok(meta) = entry.metadata() else { continue };
                result.videos.push(FileEntry {
                    path,
                    size: meta.len(),
                    modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                });
                if result.videos.len() % 50 == 0 {
                    on_found(result.videos.len());
                }
            }
        }
    }
    result.videos.sort_by(|a, b| a.path.cmp(&b.path));
    on_found(result.videos.len());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusions_match_reference_script() {
        for dir in ["$RECYCLE.BIN", "System Volume Information", ".Trashes", ".Spotlight-V100", ".fseventsd",
            "Adobe Premiere Pro Video Previews", "Adobe Premiere Pro Audio Previews", "Adobe Premiere Pro Auto-Save",
            "Media Cache Files", "Media Cache", "Peak Files", "Projekt.PRV"] {
            assert!(excluded_dir(dir), "{dir}");
        }
        for dir in ["Dovolenka 2024", "Premiere", "Cache"] {
            assert!(!excluded_dir(dir), "{dir}");
        }
        assert!(excluded_file("._P1000123.MOV"));
        assert!(excluded_file("Rendered - 1f3a.mpeg"));
        assert!(!excluded_file("P1000123.MOV"));
    }
}
