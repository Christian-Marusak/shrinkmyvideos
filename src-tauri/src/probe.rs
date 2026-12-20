//! Analysis of a single video via ffprobe.

use crate::sys;
use crate::tools::Tools;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::process::Stdio;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoInfo {
    pub codec: String,
    pub pix_fmt: String,
    pub audio_codec: String,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
}

impl VideoInfo {
    /// More than 8 bits per channel (10, 12, 14, 16) – encoded as HEVC Main10.
    pub fn ten_bit(&self) -> bool {
        let p = self.pix_fmt.as_str();
        ["p10", "p12", "p14", "p16", "p010", "p012", "p016", "p210", "p212", "p216", "p410", "p412", "p416"]
            .iter()
            .any(|tag| p.contains(tag))
    }

    /// Already HEVC or AV1 – not offered.
    pub fn already_small(&self) -> bool {
        self.codec == "hevc" || self.codec == "av1"
    }
}

pub fn probe(tools: &Tools, path: &Path) -> Option<VideoInfo> {
    let out = sys::command(&tools.ffprobe)
        .args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse(&out.stdout)
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

pub fn parse(json: &[u8]) -> Option<VideoInfo> {
    let root: Value = serde_json::from_slice(json).ok()?;
    let streams = root.get("streams")?.as_array()?;
    // the first video stream that is not cover art
    let video = streams.iter().find(|s| {
        s["codec_type"] == "video" && s["disposition"]["attached_pic"].as_i64().unwrap_or(0) != 1
    })?;
    let audio = streams.iter().find(|s| s["codec_type"] == "audio");
    let duration = number(&root["format"]["duration"])
        .or_else(|| number(&video["duration"]))
        .unwrap_or(0.0);
    Some(VideoInfo {
        codec: video["codec_name"].as_str().unwrap_or("").to_string(),
        pix_fmt: video["pix_fmt"].as_str().unwrap_or("").to_string(),
        audio_codec: audio.and_then(|a| a["codec_name"].as_str()).unwrap_or("").to_string(),
        duration,
        width: video["width"].as_u64().unwrap_or(0) as u32,
        height: video["height"].as_u64().unwrap_or(0) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_video_and_skips_cover_art() {
        let json = br#"{"streams":[
            {"codec_type":"video","codec_name":"mjpeg","disposition":{"attached_pic":1}},
            {"codec_type":"video","codec_name":"h264","pix_fmt":"yuv422p10le","width":3840,"height":2160,"disposition":{"attached_pic":0}},
            {"codec_type":"audio","codec_name":"pcm_s16be"}],
            "format":{"duration":"12.500000"}}"#;
        let info = parse(json).unwrap();
        assert_eq!(info.codec, "h264");
        assert_eq!(info.audio_codec, "pcm_s16be");
        assert_eq!((info.width, info.height), (3840, 2160));
        assert!((info.duration - 12.5).abs() < 1e-9);
        assert!(info.ten_bit());
    }

    #[test]
    fn bit_depth_detection() {
        let mk = |p: &str| VideoInfo { codec: "h264".into(), pix_fmt: p.into(), audio_codec: String::new(), duration: 1.0, width: 1, height: 1 };
        assert!(!mk("yuv420p").ten_bit());
        assert!(!mk("yuvj420p").ten_bit());
        assert!(!mk("nv12").ten_bit());
        assert!(!mk("yuv410p").ten_bit());
        assert!(mk("yuv420p10le").ten_bit());
        assert!(mk("yuv422p12le").ten_bit());
        assert!(mk("p010le").ten_bit());
    }

    #[test]
    fn no_video_stream_is_unreadable() {
        assert!(parse(br#"{"streams":[{"codec_type":"audio","codec_name":"aac"}],"format":{}}"#).is_none());
        assert!(parse(b"nonsense").is_none());
    }
}
