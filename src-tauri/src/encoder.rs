//! Encoder selection and the ffmpeg command line. The rules are carried over from prekoduj-videa.ps1.

use crate::probe::VideoInfo;
use crate::sys;
use crate::tools::Tools;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EncoderKind {
    #[serde(rename = "hevc_nvenc")]
    Nvenc,
    #[serde(rename = "hevc_amf")]
    Amf,
    #[serde(rename = "hevc_qsv")]
    Qsv,
    /// Apple VideoToolbox (macOS)
    #[serde(rename = "hevc_videotoolbox")]
    VideoToolbox,
    #[serde(rename = "libx265")]
    X265,
}

impl EncoderKind {
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            EncoderKind::Nvenc => "hevc_nvenc",
            EncoderKind::Amf => "hevc_amf",
            EncoderKind::Qsv => "hevc_qsv",
            EncoderKind::VideoToolbox => "hevc_videotoolbox",
            EncoderKind::X265 => "libx265",
        }
    }

    pub fn is_gpu(self) -> bool {
        self != EncoderKind::X265
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct EncoderSetup {
    pub kind: EncoderKind,
    /// this ffmpeg build supports multi-threaded pixel format conversion (`scale=threads=0`)
    pub scale_threads: bool,
}

pub const DEFAULT_QUALITY: u32 = 23;

/// VideoToolbox quality (`-q:v`, 1–100, higher is better) for our quality number (lower is better).
/// The default 23 gives 62. Constant quality works on Apple Silicon only.
pub fn videotoolbox_quality(quality: u32) -> u32 {
    108u32.saturating_sub(quality * 2).clamp(30, 90)
}

fn trial(tools: &Tools, extra: &[&str]) -> bool {
    sys::command(&tools.ffmpeg)
        .args(["-nostdin", "-hide_banner", "-loglevel", "quiet", "-f", "lavfi", "-i", "color=black:s=256x256:d=0.1"])
        .args(extra)
        .args(["-frames:v", "1", "-f", "null", "-"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Every encoder that actually works on this computer (checked by encoding a single frame),
/// recommended first: graphics cards, then the processor. Empty when the bundled ffmpeg has no
/// HEVC encoder that works here (e.g. a hardware-only build on a computer without that hardware).
pub fn detect_all(tools: &Tools) -> Vec<EncoderKind> {
    let candidates =
        [EncoderKind::VideoToolbox, EncoderKind::Nvenc, EncoderKind::Amf, EncoderKind::Qsv, EncoderKind::X265];
    candidates
        .into_iter()
        .filter(|k| match k {
            // tried with the quality setting we really use: on Intel Macs the hardware encoder
            // has no constant quality, so it is not offered there
            EncoderKind::VideoToolbox => {
                cfg!(target_os = "macos")
                    && trial(tools, &["-c:v", k.ffmpeg_name(), "-q:v", "62", "-allow_sw", "0", "-pix_fmt", "nv12"])
            }
            _ => trial(tools, &["-c:v", k.ffmpeg_name()]),
        })
        .collect()
}

/// Whether this ffmpeg build supports multi-threaded pixel format conversion.
pub fn detect_scale_threads(tools: &Tools) -> bool {
    trial(tools, &["-vf", "scale=threads=0,format=yuv420p"])
}

/// The default encoder: a graphics card if one works, otherwise the processor.
/// (If nothing works at all, x265 is returned and the encode fails with a clear error.)
pub fn detect(tools: &Tools) -> EncoderSetup {
    let kind = detect_all(tools).first().copied().unwrap_or(EncoderKind::X265);
    EncoderSetup { kind, scale_threads: detect_scale_threads(tools) }
}

/// Videos encoded at once: 2–4 on a GPU depending on processor cores, always 1 with x265.
pub fn default_parallel(kind: EncoderKind, cores: usize) -> usize {
    if kind.is_gpu() {
        (cores / 6).clamp(2, 4)
    } else {
        1
    }
}

fn s(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

pub fn video_args(setup: &EncoderSetup, quality: u32, ten_bit: bool) -> Vec<String> {
    let q = quality.to_string();
    let gpu_fmt = if ten_bit { "p010le" } else { "nv12" };
    let (mut args, pix_fmt) = match setup.kind {
        EncoderKind::Nvenc => (
            s(&["-c:v", "hevc_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "vbr", "-cq", &q, "-b:v", "0",
                "-spatial-aq", "1", "-temporal-aq", "1"]),
            gpu_fmt,
        ),
        EncoderKind::Amf => (
            s(&["-c:v", "hevc_amf", "-quality", "quality", "-rc", "cqp",
                "-qp_i", &quality.saturating_sub(1).to_string(), "-qp_p", &(quality + 1).to_string()]),
            gpu_fmt,
        ),
        EncoderKind::Qsv => (s(&["-c:v", "hevc_qsv", "-preset", "slower", "-global_quality", &q]), gpu_fmt),
        EncoderKind::VideoToolbox => (
            s(&["-c:v", "hevc_videotoolbox", "-q:v", &videotoolbox_quality(quality).to_string(), "-allow_sw", "0"]),
            gpu_fmt,
        ),
        EncoderKind::X265 => (
            s(&["-c:v", "libx265", "-preset", "medium", "-crf", &quality.saturating_sub(1).to_string(),
                "-x265-params", "log-level=error"]),
            if ten_bit { "yuv420p10le" } else { "yuv420p" },
        ),
    };
    // convert the pixel format (e.g. 4:2:2 -> 4:2:0) on all cores, not just one
    if setup.scale_threads {
        args.extend(s(&["-vf", &format!("scale=threads=0,format={pix_fmt}")]));
    } else {
        args.extend(s(&["-pix_fmt", pix_fmt]));
    }
    args.extend(s(&["-profile:v", if ten_bit { "main10" } else { "main" }]));
    args
}

/// `.mov` stays `.mov`, `.mp4` stays `.mp4` (keeping the original letter case), everything else goes to `.mp4`.
pub fn output_ext(src: &Path) -> String {
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext.to_lowercase().as_str() {
        "mov" | "mp4" => ext.to_string(),
        _ => "mp4".to_string(),
    }
}

/// Audio is copied untouched in `.mov` (the GH5 stores uncompressed audio there) and when it is AAC, AC3 or MP3.
pub fn audio_args(out_ext: &str, audio_codec: &str) -> Vec<String> {
    if out_ext.eq_ignore_ascii_case("mov") || ["aac", "ac3", "eac3", "mp3"].contains(&audio_codec) {
        s(&["-c:a", "copy"])
    } else {
        s(&["-c:a", "aac", "-b:a", "320k"])
    }
}

/// The full ffmpeg command for one video. Progress goes to standard output (`-progress pipe:1`).
pub fn build_args(setup: &EncoderSetup, quality: u32, src: &Path, info: &VideoInfo, tmp: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    let mut push = |items: Vec<String>| args.extend(items.into_iter().map(OsString::from));
    push(s(&["-nostdin", "-xerror", "-hide_banner", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-y", "-i"]));
    args.push(src.as_os_str().to_os_string());
    let mut push = |items: Vec<String>| args.extend(items.into_iter().map(OsString::from));
    // only the first video stream and all audio streams; drop data streams (timecode)
    push(s(&["-map", "0:v:0", "-map", "0:a?", "-dn", "-map_metadata", "0"]));
    push(video_args(setup, quality, info.ten_bit()));
    // hvc1: so that QuickTime and the iPhone can play the video
    push(s(&["-tag:v", "hvc1"]));
    push(audio_args(&output_ext(src), &info.audio_codec));
    // no +faststart: it rewrites the whole file for nothing and caused stalls on USB drives
    push(s(&["-movflags", "+use_metadata_tags"]));
    args.push(tmp.as_os_str().to_os_string());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(pix: &str, audio: &str) -> VideoInfo {
        VideoInfo { codec: "h264".into(), pix_fmt: pix.into(), audio_codec: audio.into(), duration: 10.0, width: 1920, height: 1080 }
    }

    fn joined(args: &[OsString]) -> String {
        args.iter().map(|a| a.to_string_lossy().to_string()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn nvenc_command_matches_reference() {
        let setup = EncoderSetup { kind: EncoderKind::Nvenc, scale_threads: true };
        let cmd = joined(&build_args(&setup, 23, Path::new("in.MOV"), &info("yuv422p10le", "pcm_s16be"), Path::new("in.hevcpart.MOV")));
        assert_eq!(
            cmd,
            "-nostdin -xerror -hide_banner -loglevel error -nostats -progress pipe:1 -y -i in.MOV \
             -map 0:v:0 -map 0:a? -dn -map_metadata 0 \
             -c:v hevc_nvenc -preset p6 -tune hq -rc vbr -cq 23 -b:v 0 -spatial-aq 1 -temporal-aq 1 \
             -vf scale=threads=0,format=p010le -profile:v main10 -tag:v hvc1 -c:a copy \
             -movflags +use_metadata_tags in.hevcpart.MOV"
        );
        assert!(!cmd.contains("faststart"));
    }

    #[test]
    fn eight_bit_goes_to_main_nv12() {
        let setup = EncoderSetup { kind: EncoderKind::Nvenc, scale_threads: false };
        let args = video_args(&setup, 23, false).join(" ");
        assert!(args.ends_with("-pix_fmt nv12 -profile:v main"));
    }

    #[test]
    fn x265_uses_crf_one_lower() {
        let setup = EncoderSetup { kind: EncoderKind::X265, scale_threads: true };
        let args = video_args(&setup, 23, true).join(" ");
        assert!(args.contains("-crf 22"));
        assert!(args.contains("format=yuv420p10le"));
    }

    #[test]
    fn videotoolbox_uses_constant_quality() {
        let setup = EncoderSetup { kind: EncoderKind::VideoToolbox, scale_threads: true };
        let args = video_args(&setup, 23, true).join(" ");
        assert_eq!(
            args,
            "-c:v hevc_videotoolbox -q:v 62 -allow_sw 0 -vf scale=threads=0,format=p010le -profile:v main10"
        );
        assert!(video_args(&setup, 23, false).join(" ").ends_with("format=nv12 -profile:v main"));
        // a lower number means better quality in both scales
        assert!(videotoolbox_quality(18) > videotoolbox_quality(28));
        assert_eq!(default_parallel(EncoderKind::VideoToolbox, 8), 2);
    }

    #[test]
    fn container_and_audio_rules() {
        assert_eq!(output_ext(Path::new("a.MOV")), "MOV");
        assert_eq!(output_ext(Path::new("a.mp4")), "mp4");
        assert_eq!(output_ext(Path::new("a.MTS")), "mp4");
        assert_eq!(output_ext(Path::new("a.avi")), "mp4");
        assert_eq!(audio_args("MOV", "pcm_s16be").join(" "), "-c:a copy");
        assert_eq!(audio_args("mp4", "ac3").join(" "), "-c:a copy");
        assert_eq!(audio_args("mp4", "pcm_s16le").join(" "), "-c:a aac -b:a 320k");
    }

    #[test]
    fn parallel_count() {
        assert_eq!(default_parallel(EncoderKind::Nvenc, 4), 2);
        assert_eq!(default_parallel(EncoderKind::Nvenc, 12), 2);
        assert_eq!(default_parallel(EncoderKind::Nvenc, 24), 4);
        assert_eq!(default_parallel(EncoderKind::Nvenc, 64), 4);
        assert_eq!(default_parallel(EncoderKind::X265, 64), 1);
    }
}
