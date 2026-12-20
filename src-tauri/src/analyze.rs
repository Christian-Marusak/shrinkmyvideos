//! Analysis of the videos found: ffprobe (with a cache) and the decision on what is offered for re-encoding.

use crate::cache::Cache;
use crate::probe::{probe, VideoInfo};
use crate::scanner::{FileEntry, ScanResult};
use crate::tools::Tools;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

/// One row of the video table.
#[derive(Clone, Debug, Serialize)]
pub struct VideoItem {
    pub path: String,
    /// path relative to the selected folder
    pub rel: String,
    pub name: String,
    pub dir: String,
    pub size: u64,
    pub modified_ms: i64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub codec: String,
    pub pix_fmt: String,
    pub ten_bit: bool,
    pub mbps: f64,
    /// rough estimate of the size after re-encoding
    pub est_size: u64,
    /// why the video is not offered (unreadable, already_*) or offered but not checked:
    /// unreadable | already_hevc | already_av1 | has_hevc_copy | low_bitrate
    pub note: Option<String>,
    /// warning for videos that may be editing material: prores | ten_bit_422
    pub warning: Option<String>,
    /// can be selected for re-encoding
    pub offer: bool,
    /// checked by default
    pub checked: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct AnalyzeStats {
    pub from_cache: usize,
    pub probed: usize,
}

pub fn mtime_ms(entry: &FileEntry) -> i64 {
    entry.modified.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Below this value (Mb/s) re-encoding will probably not make the video smaller.
/// The baseline is 15 Mb/s for 1080p; other resolutions are scaled by pixel count.
pub fn low_bitrate_limit(width: u32, height: u32) -> f64 {
    let pixels = (width as f64 * height as f64).max(1.0);
    15.0 * (pixels / (1920.0 * 1080.0)).powf(0.75)
}

fn has_hevc_copy(path: &Path, all_lower: &std::collections::HashSet<String>) -> bool {
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem().and_then(|s| s.to_str())) else {
        return false;
    };
    let own_ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    [own_ext.as_str(), "mp4", "mov"].iter().any(|ext| {
        let candidate = dir.join(format!("{stem}_HEVC.{ext}"));
        all_lower.contains(&candidate.to_string_lossy().to_lowercase())
    })
}

pub fn build_item(entry: &FileEntry, roots: &[PathBuf], info: Option<&VideoInfo>, scan: &ScanResult) -> VideoItem {
    let path = &entry.path;
    let root = roots.iter().filter(|r| path.starts_with(r)).max_by_key(|r| r.as_os_str().len());
    let rel = root
        .and_then(|r| path.strip_prefix(r).ok())
        .map(|p| p.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let dir = Path::new(&rel).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();

    let mut item = VideoItem {
        path: path.to_string_lossy().to_string(),
        rel,
        name,
        dir,
        size: entry.size,
        modified_ms: mtime_ms(entry),
        duration: 0.0,
        width: 0,
        height: 0,
        codec: String::new(),
        pix_fmt: String::new(),
        ten_bit: false,
        mbps: 0.0,
        est_size: entry.size,
        note: Some("unreadable".to_string()),
        warning: None,
        offer: false,
        checked: false,
    };
    let Some(info) = info else { return item };

    item.duration = info.duration;
    item.width = info.width;
    item.height = info.height;
    item.codec = info.codec.clone();
    item.pix_fmt = info.pix_fmt.clone();
    item.ten_bit = info.ten_bit();
    item.mbps = if info.duration > 0.0 { entry.size as f64 * 8.0 / info.duration / 1e6 } else { 0.0 };
    item.note = None;

    if info.already_small() {
        item.note = Some(format!("already_{}", info.codec));
        return item;
    }
    item.offer = true;
    item.checked = true;
    let prores = info.codec == "prores";
    if prores {
        item.warning = Some("prores".to_string());
    } else if item.ten_bit && info.pix_fmt.contains("422") {
        item.warning = Some("ten_bit_422".to_string());
    }
    if item.mbps > 0.0 && item.mbps < low_bitrate_limit(info.width, info.height) {
        item.note = Some("low_bitrate".to_string());
        item.checked = false;
    } else {
        // rough estimate: camera H.264 shrinks to about a quarter, ProRes even more
        let ratio = if prores { 0.12 } else { 0.25 };
        item.est_size = (entry.size as f64 * ratio) as u64;
    }
    // an `_HEVC` copy already lies next to it: still selectable, only not checked by default
    if has_hevc_copy(path, &scan.all_lower) {
        item.note = Some("has_hevc_copy".to_string());
        item.checked = false;
    }
    item
}

/// Analyzes all the videos found. `progress(done, total)`.
pub fn analyze(
    tools: &Tools,
    cache: Option<&Cache>,
    roots: &[PathBuf],
    scan: &ScanResult,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> (Vec<VideoItem>, AnalyzeStats) {
    let total = scan.videos.len();
    let mut infos: Vec<Option<VideoInfo>> = vec![None; total];
    let mut misses: Vec<usize> = Vec::new();
    for (i, entry) in scan.videos.iter().enumerate() {
        let hit = cache.and_then(|c| c.get(&entry.path.to_string_lossy(), entry.size, mtime_ms(entry)));
        match hit {
            Some(info) => infos[i] = Some(info),
            None => misses.push(i),
        }
    }
    let from_cache = total - misses.len();
    progress(from_cache, total);

    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(from_cache);
    let found: Mutex<Vec<(usize, Option<VideoInfo>)>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
    std::thread::scope(|scope| {
        for _ in 0..workers.min(misses.len()) {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some(&i) = misses.get(k) else { break };
                let info = probe(tools, &scan.videos[i].path);
                found.lock().unwrap().push((i, info));
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
            });
        }
    });

    let found = found.into_inner().unwrap();
    let probed = found.len();
    let mut fresh: Vec<(String, u64, i64, VideoInfo)> = Vec::new();
    for (i, info) in found {
        if let Some(info) = &info {
            let entry = &scan.videos[i];
            fresh.push((entry.path.to_string_lossy().to_string(), entry.size, mtime_ms(entry), info.clone()));
        }
        infos[i] = info;
    }
    // unreadable files are not cached – it may be a temporary disk error
    if let Some(cache) = cache {
        cache.put_many(&fresh);
    }

    let items = scan
        .videos
        .iter()
        .zip(infos.iter())
        .map(|(entry, info)| build_item(entry, roots, info.as_ref(), scan))
        .collect();
    (items, AnalyzeStats { from_cache, probed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_bitrate_limit_scales_with_resolution() {
        assert!((low_bitrate_limit(1920, 1080) - 15.0).abs() < 1e-9);
        assert!(low_bitrate_limit(3840, 2160) > 40.0 && low_bitrate_limit(3840, 2160) < 45.0);
        assert!(low_bitrate_limit(1280, 720) < 10.0);
    }
}
