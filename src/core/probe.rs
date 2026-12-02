use std::path::Path;
use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::core::ffmpeg::Ffmpeg;
use crate::core::model::{MediaKind, MediaMeta};
use crate::core::util::extension_of;

pub fn probe(ffmpeg: &Ffmpeg, path: &Path, kind: MediaKind) -> MediaMeta {
    if kind == MediaKind::Image {
        let ext = extension_of(path);
        if matches!(ext.as_str(), "heic" | "heif")
            && let Some((width, height)) = heic_dimensions(path)
        {
            let mut meta = MediaMeta::from_dims(Some((width, height)));
            meta.video_codec = Some(ext);
            return meta;
        }
    }
    if kind == MediaKind::Image
        && let Ok((width, height)) = image::image_dimensions(path)
    {
        let mut meta = MediaMeta::from_dims(Some((width, height)));
        meta.video_codec = Some(extension_of(path));
        return meta;
    }

    if let Some(ffprobe) = &ffmpeg.ffprobe
        && let Some(meta) = probe_with_ffprobe(ffprobe, path)
    {
        return meta;
    }

    probe_with_ffmpeg(ffmpeg, path)
}

pub fn heic_dimensions(path: &Path) -> Option<(u32, u32)> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("/usr/bin/sips")
            .args(["-g", "pixelWidth", "-g", "pixelHeight"])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_sips_dimensions(&String::from_utf8_lossy(&output.stdout))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

fn parse_sips_dimensions(text: &str) -> Option<(u32, u32)> {
    let mut width = None;
    let mut height = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("pixelWidth:") {
            width = value.trim().parse().ok();
        } else if let Some(value) = line.strip_prefix("pixelHeight:") {
            height = value.trim().parse().ok();
        }
    }
    Some((width?, height?))
}

#[derive(Debug, Deserialize)]
struct ProbeOutput {
    streams: Option<Vec<ProbeStream>>,
    format: Option<ProbeFormat>,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    bit_rate: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProbeFormat {
    duration: Option<String>,
    bit_rate: Option<String>,
}

fn probe_with_ffprobe(ffprobe: &Path, path: &Path) -> Option<MediaMeta> {
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let parsed: ProbeOutput = serde_json::from_str(&text).ok()?;
    let mut meta = MediaMeta::default();

    if let Some(streams) = &parsed.streams {
        if let Some(video) = streams
            .iter()
            .find(|stream| stream.codec_type.as_deref() == Some("video"))
        {
            meta.width = video.width;
            meta.height = video.height;
            meta.video_codec = video.codec_name.clone();
            meta.fps = video
                .avg_frame_rate
                .as_deref()
                .and_then(parse_fps)
                .or_else(|| video.r_frame_rate.as_deref().and_then(parse_fps));
        }
        if let Some(audio) = streams
            .iter()
            .find(|stream| stream.codec_type.as_deref() == Some("audio"))
        {
            meta.audio_codec = audio.codec_name.clone();
            meta.audio_bitrate_kbps = audio
                .bit_rate
                .as_deref()
                .and_then(|value| value.parse::<u32>().ok())
                .map(|bps| bps / 1000);
        }
    }

    let bitrate = parsed
        .format
        .as_ref()
        .and_then(|format| format.bit_rate.as_deref())
        .and_then(|value| value.parse::<u32>().ok())
        .map(|bps| bps / 1000);
    if meta.audio_bitrate_kbps.is_none() {
        meta.audio_bitrate_kbps = bitrate.filter(|_| meta.audio_codec.is_some());
    }
    meta.duration_s = parsed
        .format
        .as_ref()
        .and_then(|format| format.duration.as_deref())
        .and_then(|value| value.parse::<f64>().ok());

    Some(meta)
}

fn probe_with_ffmpeg(ffmpeg: &Ffmpeg, path: &Path) -> MediaMeta {
    let output = Command::new(&ffmpeg.ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return MediaMeta::default();
    };
    let text = String::from_utf8_lossy(&output.stderr);
    parse_ffmpeg_info(&text)
}

pub fn parse_fps(value: &str) -> Option<f64> {
    let (num, den) = value.split_once('/')?;
    let num: f64 = num.trim().parse().ok()?;
    let den: f64 = den.trim().parse().ok()?;
    if den == 0.0 || num == 0.0 {
        None
    } else {
        Some(num / den)
    }
}

fn parse_hms(value: &str) -> Option<f64> {
    let mut parts = value.trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn parse_ffmpeg_info(text: &str) -> MediaMeta {
    let mut meta = MediaMeta::default();

    if let Some(pos) = text.find("Duration: ") {
        let rest = &text[pos + "Duration: ".len()..];
        let duration = rest.split(',').next().unwrap_or("").trim();
        meta.duration_s = parse_hms(duration);
    }

    for line in text.lines() {
        if meta.video_codec.is_none()
            && let Some(pos) = line.find("Video: ")
        {
            let rest = &line[pos + "Video: ".len()..];
            meta.video_codec = rest
                .split([' ', ','])
                .next()
                .filter(|token| !token.is_empty())
                .map(str::to_string);
            if let Some((width, height)) = find_dimensions(rest) {
                meta.width = Some(width);
                meta.height = Some(height);
            }
            meta.fps = find_fps(rest);
        }
        if meta.audio_codec.is_none()
            && let Some(pos) = line.find("Audio: ")
        {
            let rest = &line[pos + "Audio: ".len()..];
            meta.audio_codec = rest
                .split([' ', ','])
                .next()
                .filter(|token| !token.is_empty())
                .map(str::to_string);
        }
    }

    meta
}

fn find_dimensions(text: &str) -> Option<(u32, u32)> {
    for token in text.split([' ', ',', '(', ')']) {
        if let Some((width, height)) = token.split_once('x')
            && let (Ok(width), Ok(height)) = (width.parse::<u32>(), height.parse::<u32>())
            && width > 0
            && height > 0
        {
            return Some((width, height));
        }
    }
    None
}

fn find_fps(text: &str) -> Option<f64> {
    let marker = " fps";
    let pos = text.find(marker)?;
    let before = &text[..pos];
    let value = before
        .rsplit_once(',')
        .map(|(_, tail)| tail.trim())
        .unwrap_or(before.trim());
    value.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fps_fractions() {
        assert_eq!(parse_fps("30/1"), Some(30.0));
        assert!((parse_fps("30000/1001").unwrap() - 29.97).abs() < 0.01);
        assert_eq!(parse_fps("0/0"), None);
        assert_eq!(parse_fps("nonsense"), None);
    }

    #[test]
    fn parses_ffmpeg_stderr() {
        let text = "\
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'clip.mp4':
  Duration: 00:00:03.00, start: 0.000000, bitrate: 2907 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, progressive), 1280x720 [SAR 1:1 DAR 16:9], 2776 kb/s, 30 fps, 30 tbr
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 128 kb/s
";
        let meta = parse_ffmpeg_info(text);
        assert_eq!(meta.duration_s, Some(3.0));
        assert_eq!(meta.width, Some(1280));
        assert_eq!(meta.height, Some(720));
        assert_eq!(meta.video_codec.as_deref(), Some("h264"));
        assert_eq!(meta.audio_codec.as_deref(), Some("aac"));
        assert_eq!(meta.fps, Some(30.0));
    }

    #[test]
    fn parses_sips_dimensions() {
        let text = "/tmp/IMG_0001.heic\n  pixelWidth: 4032\n  pixelHeight: 3024\n";
        assert_eq!(parse_sips_dimensions(text), Some((4032, 3024)));
        assert_eq!(parse_sips_dimensions("nope"), None);
    }
}
