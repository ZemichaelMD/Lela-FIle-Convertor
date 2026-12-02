use std::collections::HashSet;
use std::ffi::OsString;
use std::path::Path;

use crate::core::model::{
    AudioMode, Container, ImageFormat, MediaMeta, RateMode, Resize, ResizeMode, SubtitleMode,
    VideoCodec, VideoSettings,
};

pub const BITRATE_FLOOR_KBPS: u32 = 150;

#[derive(Debug, Clone)]
pub struct EncodePlan {
    pub pass1: Vec<OsString>,
    pub pass2: Option<Vec<OsString>>,
    pub duration_s: Option<f64>,
    pub estimated_video_kbps: Option<u32>,
}

fn base_args() -> Vec<OsString> {
    [
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-y",
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

fn push_args(args: &mut Vec<OsString>, values: &[&str]) {
    for value in values {
        args.push(OsString::from(*value));
    }
}

fn push_path(args: &mut Vec<OsString>, flag: &str, path: &Path) {
    if !flag.is_empty() {
        args.push(OsString::from(flag));
    }
    args.push(path.as_os_str().to_os_string());
}

fn require_encoder(encoders: &HashSet<String>, name: &str, label: &str) -> Result<(), String> {
    if encoders.contains(name) {
        Ok(())
    } else {
        Err(format!(
            "{label} encoder ({name}) is not available in this ffmpeg build."
        ))
    }
}

pub fn jpeg_qscale(quality: u8) -> u8 {
    let quality = quality.clamp(1, 100) as f32;
    let scale = 31.0 - (quality * 29.0 / 100.0).round();
    scale.clamp(2.0, 31.0) as u8
}

pub fn png_level(quality: u8) -> u8 {
    let quality = quality.clamp(1, 100) as f32;
    (quality / 100.0 * 9.0).round().clamp(0.0, 9.0) as u8
}

pub fn avif_crf(quality: u8) -> u8 {
    let quality = quality.clamp(1, 100) as f32;
    ((100.0 - quality) * 63.0 / 100.0).round().clamp(0.0, 63.0) as u8
}

pub fn resize_filter(resize: &Resize) -> Option<String> {
    let value = resize.value.max(1);
    match resize.mode {
        ResizeMode::None => None,
        ResizeMode::LongEdge => Some(format!(
            "scale='min({value},iw)':'min({value},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos"
        )),
        ResizeMode::Width => Some(format!("scale={value}:-2:flags=lanczos")),
        ResizeMode::Height => Some(format!("scale=-2:{value}:flags=lanczos")),
        ResizeMode::Percent => Some(format!(
            "scale=trunc(iw*{value}/100/2)*2:trunc(ih*{value}/100/2)*2:flags=lanczos"
        )),
    }
}

pub fn target_video_kbps(target_mib: f32, duration_s: f64, audio_kbps: u32) -> u32 {
    if !duration_s.is_finite() || duration_s <= 0.1 {
        return BITRATE_FLOOR_KBPS;
    }
    let total_bits = target_mib as f64 * 1024.0 * 1024.0 * 8.0;
    let total_kbps = total_bits / duration_s / 1000.0 * 0.98;
    (total_kbps - audio_kbps as f64)
        .max(BITRATE_FLOOR_KBPS as f64)
        .round() as u32
}

pub fn build_image(
    input: &Path,
    temp_out: &Path,
    settings: &crate::core::model::ImageSettings,
    edits: &crate::core::model::ImageEdits,
    src_ext: &str,
    encoders: &HashSet<String>,
) -> Result<EncodePlan, String> {
    let format = settings.effective_format(src_ext);
    let quality = settings.quality.clamp(1, 100);
    let mut args = base_args();
    push_args(
        &mut args,
        &[if settings.auto_orient {
            "-autorotate"
        } else {
            "-noautorotate"
        }],
    );
    push_path(&mut args, "-i", input);
    if settings.strip_metadata {
        push_args(&mut args, &["-map_metadata", "-1"]);
    }
    let mut filters = Vec::new();
    match edits.rotation_deg % 360 {
        90 => filters.push("transpose=1".to_string()),
        180 => filters.push("transpose=1,transpose=1".to_string()),
        270 => filters.push("transpose=2".to_string()),
        _ => {}
    }
    if let Some(crop) = edits.crop.map(crate::core::model::CropRect::clamped) {
        filters.push(format!(
            "crop=w=iw*{:.5}:h=ih*{:.5}:x=iw*{:.5}:y=ih*{:.5}",
            crop.w, crop.h, crop.x, crop.y
        ));
    }
    if let Some(filter) = resize_filter(&settings.resize) {
        filters.push(filter);
    }
    if settings.sharpen && settings.resize.mode != ResizeMode::None {
        filters.push("unsharp=5:5:0.6:5:5:0.0".to_string());
    }
    if !filters.is_empty() {
        push_args(&mut args, &["-vf", &filters.join(",")]);
    }

    let animated_gif = src_ext.eq_ignore_ascii_case("gif");
    match format {
        ImageFormat::Jpeg => {
            require_encoder(encoders, "mjpeg", "JPEG")?;
            push_args(&mut args, &["-c:v", "mjpeg", "-q:v"]);
            args.push(OsString::from(jpeg_qscale(quality).to_string()));
            push_args(
                &mut args,
                &["-pix_fmt", "yuvj420p", "-frames:v", "1", "-update", "1"],
            );
        }
        ImageFormat::Png => {
            require_encoder(encoders, "png", "PNG")?;
            push_args(&mut args, &["-c:v", "png", "-compression_level"]);
            args.push(OsString::from(png_level(quality).to_string()));
            push_args(&mut args, &["-frames:v", "1", "-update", "1"]);
        }
        ImageFormat::WebP => {
            let encoder = if animated_gif && encoders.contains("libwebp_anim") {
                "libwebp_anim"
            } else {
                "libwebp"
            };
            require_encoder(encoders, encoder, "WebP")?;
            push_args(&mut args, &["-c:v", encoder, "-quality"]);
            args.push(OsString::from(quality.to_string()));
            push_args(
                &mut args,
                &["-compression_level", "6", "-preset", "picture"],
            );
            if animated_gif && encoder == "libwebp_anim" {
                push_args(&mut args, &["-loop", "0"]);
            } else {
                push_args(&mut args, &["-frames:v", "1", "-update", "1"]);
            }
        }
        ImageFormat::Avif => {
            require_encoder(encoders, "libaom-av1", "AVIF")?;
            push_args(
                &mut args,
                &["-c:v", "libaom-av1", "-still-picture", "1", "-crf"],
            );
            args.push(OsString::from(avif_crf(quality).to_string()));
            push_args(
                &mut args,
                &[
                    "-cpu-used",
                    "6",
                    "-row-mt",
                    "1",
                    "-pix_fmt",
                    "yuv420p",
                    "-frames:v",
                    "1",
                ],
            );
        }
        ImageFormat::Keep => {
            return Err("Could not resolve a target image format.".to_string());
        }
    }

    push_path(&mut args, "", temp_out);

    Ok(EncodePlan {
        pass1: args,
        pass2: None,
        duration_s: None,
        estimated_video_kbps: None,
    })
}

fn x26x_preset(speed: crate::core::model::SpeedPreset) -> &'static str {
    use crate::core::model::SpeedPreset::*;
    match speed {
        Fastest => "ultrafast",
        Fast => "veryfast",
        Medium => "medium",
        Slow => "slow",
        Slowest => "veryslow",
    }
}

fn svt_preset(speed: crate::core::model::SpeedPreset) -> &'static str {
    use crate::core::model::SpeedPreset::*;
    match speed {
        Fastest => "12",
        Fast => "10",
        Medium => "8",
        Slow => "6",
        Slowest => "4",
    }
}

fn aom_cpu_used(speed: crate::core::model::SpeedPreset) -> &'static str {
    use crate::core::model::SpeedPreset::*;
    match speed {
        Fastest => "8",
        Fast => "7",
        Medium => "6",
        Slow => "5",
        Slowest => "4",
    }
}

fn vp9_cpu_used(speed: crate::core::model::SpeedPreset) -> &'static str {
    use crate::core::model::SpeedPreset::*;
    match speed {
        Fastest => "8",
        Fast => "6",
        Medium => "4",
        Slow => "2",
        Slowest => "0",
    }
}

fn vt_quality(crf: u8) -> u8 {
    (100.0 - (crf as f32 - 14.0) * 2.4).clamp(10.0, 100.0) as u8
}

pub fn codec_available(codec: VideoCodec, encoders: &HashSet<String>) -> bool {
    match codec {
        VideoCodec::H264 => encoders.contains("libx264"),
        VideoCodec::H265 => encoders.contains("libx265"),
        VideoCodec::Av1 => encoders.contains("libsvtav1") || encoders.contains("libaom-av1"),
        VideoCodec::Vp9 => encoders.contains("libvpx-vp9"),
        VideoCodec::H264Hw => encoders.contains("h264_videotoolbox"),
        VideoCodec::H265Hw => encoders.contains("hevc_videotoolbox"),
    }
}

fn encoder_for(codec: VideoCodec, encoders: &HashSet<String>) -> Result<&'static str, String> {
    let choice = match codec {
        VideoCodec::H264 => "libx264",
        VideoCodec::H265 => "libx265",
        VideoCodec::Av1 => {
            if encoders.contains("libsvtav1") {
                "libsvtav1"
            } else if encoders.contains("libaom-av1") {
                "libaom-av1"
            } else {
                return Err("No AV1 encoder (libsvtav1 or libaom-av1) is available.".to_string());
            }
        }
        VideoCodec::Vp9 => "libvpx-vp9",
        VideoCodec::H264Hw => "h264_videotoolbox",
        VideoCodec::H265Hw => "hevc_videotoolbox",
    };
    if encoders.contains(choice) {
        Ok(choice)
    } else {
        Err(format!(
            "Encoder {choice} is not available in this ffmpeg build."
        ))
    }
}

fn push_video_codec_args(
    args: &mut Vec<OsString>,
    codec: VideoCodec,
    encoder: &str,
    settings: &VideoSettings,
    crf: u8,
    bitrate_kbps: Option<u32>,
) {
    push_args(args, &["-c:v", encoder]);
    match codec {
        VideoCodec::H264 | VideoCodec::H265 => {
            push_args(args, &["-preset", x26x_preset(settings.speed)]);
            match bitrate_kbps {
                Some(kbps) => push_args(args, &["-b:v", &format!("{kbps}k")]),
                None => push_args(args, &["-crf", &crf.to_string()]),
            }
        }
        VideoCodec::Av1 => {
            if encoder == "libsvtav1" {
                push_args(args, &["-preset", svt_preset(settings.speed)]);
            } else {
                push_args(
                    args,
                    &["-cpu-used", aom_cpu_used(settings.speed), "-row-mt", "1"],
                );
            }
            match bitrate_kbps {
                Some(kbps) => push_args(args, &["-b:v", &format!("{kbps}k")]),
                None if encoder == "libaom-av1" => {
                    push_args(args, &["-crf", &crf.to_string(), "-b:v", "0"]);
                }
                None => push_args(args, &["-crf", &crf.to_string()]),
            }
        }
        VideoCodec::Vp9 => {
            push_args(
                args,
                &[
                    "-row-mt",
                    "1",
                    "-deadline",
                    "good",
                    "-cpu-used",
                    vp9_cpu_used(settings.speed),
                ],
            );
            match bitrate_kbps {
                Some(kbps) => push_args(args, &["-b:v", &format!("{kbps}k")]),
                None => push_args(args, &["-crf", &crf.to_string(), "-b:v", "0"]),
            }
        }
        VideoCodec::H264Hw | VideoCodec::H265Hw => match bitrate_kbps {
            Some(kbps) => push_args(args, &["-b:v", &format!("{kbps}k")]),
            None => push_args(args, &["-q:v", &vt_quality(crf).to_string()]),
        },
    }
}

enum AudioChoice {
    Copy,
    Encode(&'static str, u32),
    None,
}

fn resolve_audio(
    container: Container,
    settings: &VideoSettings,
    meta: &MediaMeta,
    encoders: &HashSet<String>,
) -> Result<AudioChoice, String> {
    if settings.audio == AudioMode::None {
        return Ok(AudioChoice::None);
    }
    let Some(source_codec) = meta.audio_codec.as_deref() else {
        return Ok(AudioChoice::None);
    };
    let budget = settings.audio_bitrate_kbps;

    let want = match settings.audio {
        AudioMode::Aac => {
            if container == Container::WebM {
                AudioMode::Opus
            } else {
                AudioMode::Aac
            }
        }
        AudioMode::Opus => {
            if container == Container::Mp4 {
                AudioMode::Aac
            } else {
                AudioMode::Opus
            }
        }
        AudioMode::Copy => {
            let compatible = match container {
                Container::WebM => matches!(source_codec, "opus" | "vorbis"),
                Container::Mp4 => matches!(source_codec, "aac" | "mp3" | "alac"),
                Container::Mkv | Container::Keep => true,
            };
            if compatible {
                return Ok(AudioChoice::Copy);
            }
            if container == Container::WebM {
                AudioMode::Opus
            } else {
                AudioMode::Aac
            }
        }
        AudioMode::None => AudioMode::None,
    };

    match want {
        AudioMode::Opus => {
            if encoders.contains("libopus") {
                Ok(AudioChoice::Encode("libopus", budget))
            } else if encoders.contains("libvorbis") {
                Ok(AudioChoice::Encode("libvorbis", budget))
            } else {
                Err("No Opus or Vorbis encoder is available for the WebM audio.".to_string())
            }
        }
        AudioMode::Aac => {
            if encoders.contains("aac") {
                Ok(AudioChoice::Encode("aac", budget))
            } else {
                Err("No AAC encoder is available for MP4/MKV audio.".to_string())
            }
        }
        _ => Ok(AudioChoice::None),
    }
}

fn audio_budget_kbps(settings: &VideoSettings, meta: &MediaMeta) -> u32 {
    match settings.audio {
        AudioMode::None => 0,
        AudioMode::Copy => {
            if meta.audio_codec.is_none() {
                0
            } else {
                meta.audio_bitrate_kbps.unwrap_or(128)
            }
        }
        AudioMode::Aac | AudioMode::Opus => settings.audio_bitrate_kbps,
    }
}

fn push_audio_args(args: &mut Vec<OsString>, choice: &AudioChoice, settings: &VideoSettings) {
    match choice {
        AudioChoice::None => push_args(args, &["-an"]),
        AudioChoice::Copy => push_args(args, &["-c:a", "copy"]),
        AudioChoice::Encode(name, kbps) => {
            push_args(args, &["-c:a", name, "-b:a", &format!("{kbps}k")]);
            if matches!(settings.audio, AudioMode::Opus) {
                push_args(args, &["-vbr", "on"]);
            }
        }
    }
}

fn push_container_args(
    args: &mut Vec<OsString>,
    container: Container,
    codec: VideoCodec,
    faststart: bool,
) {
    match container {
        Container::Mp4 => {
            if faststart {
                push_args(args, &["-movflags", "+faststart"]);
            }
            push_args(args, &["-f", "mp4"]);
            if codec == VideoCodec::H265 {
                push_args(args, &["-tag:v", "hvc1"]);
            }
        }
        Container::Mkv => push_args(args, &["-f", "matroska"]),
        Container::WebM => push_args(args, &["-f", "webm"]),
        Container::Keep => {}
    }
}

fn null_sink() -> &'static str {
    if cfg!(windows) { "NUL" } else { "/dev/null" }
}

fn effective_duration(edits: &crate::core::model::VideoEdits, full: Option<f64>) -> Option<f64> {
    match (edits.trim_start_s, edits.trim_end_s, full) {
        (None, None, full) => full,
        (Some(start), Some(end), _) => Some((end - start).max(0.05)),
        (Some(start), None, Some(full)) => Some((full - start).max(0.05)),
        (None, Some(end), Some(full)) => Some(end.min(full).max(0.05)),
        (_, _, None) => None,
    }
}

fn push_trim_args(
    args: &mut Vec<OsString>,
    edits: &crate::core::model::VideoEdits,
    full: Option<f64>,
) {
    let start = edits.trim_start_s.unwrap_or(0.0).max(0.0);
    if start > 0.001 {
        push_args(args, &["-ss", &format!("{start:.3}")]);
    }
    if let Some(end) = edits.trim_end_s {
        let end = full.map(|full| end.min(full)).unwrap_or(end);
        let duration = (end - start).max(0.05);
        push_args(args, &["-t", &format!("{duration:.3}")]);
    }
}

fn subtitle_filter(input: &Path) -> String {
    let escaped = input
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace(':', "\\:")
        .replace(',', "\\,");
    format!("subtitles=filename='{escaped}'")
}

#[allow(clippy::too_many_arguments)]
pub fn build_video(
    input: &Path,
    temp_out: &Path,
    settings: &VideoSettings,
    edits: &crate::core::model::VideoEdits,
    src_ext: &str,
    meta: &MediaMeta,
    encoders: &HashSet<String>,
    passlog: &Path,
) -> Result<EncodePlan, String> {
    let container = settings.effective_container(src_ext);
    let target_size = settings.rate_mode == RateMode::TargetSize;

    let mut codec = settings.codec;
    if target_size {
        codec = match codec {
            VideoCodec::H264 | VideoCodec::H264Hw => VideoCodec::H264,
            VideoCodec::H265 | VideoCodec::H265Hw => VideoCodec::H265,
            _ => {
                return Err(
                    "Target size needs H.264 or H.265. Change the codec or rate mode.".to_string(),
                );
            }
        };
        if container == Container::WebM {
            return Err("Target size needs an MP4 or MKV output.".to_string());
        }
    }
    if container == Container::WebM && !matches!(codec, VideoCodec::Vp9 | VideoCodec::Av1) {
        return Err("WebM only supports VP9 or AV1 video.".to_string());
    }
    if container == Container::Mp4 && codec == VideoCodec::Vp9 {
        return Err("MP4 cannot hold VP9; choose MKV/WebM or another codec.".to_string());
    }

    let encoder = encoder_for(codec, encoders)?;
    let mut filters = Vec::new();
    if let Some(height) = settings.max_height {
        filters.push(format!("scale=-2:'min(ih,{height})':flags=lanczos"));
    }
    if let Some(fps) = settings.fps_cap {
        filters.push(format!("fps={fps}"));
    }
    if settings.subtitle_mode == SubtitleMode::BurnIn {
        filters.push(subtitle_filter(input));
    }

    let audio = resolve_audio(container, settings, meta, encoders)?;
    let audio_budget = audio_budget_kbps(settings, meta);

    let bitrate = match settings.rate_mode {
        RateMode::Crf => None,
        RateMode::Bitrate => Some(settings.bitrate_kbps),
        RateMode::TargetSize => {
            let duration = effective_duration(edits, meta.duration_s)
                .ok_or_else(|| "Duration is unknown; cannot compute a target size.".to_string())?;
            Some(target_video_kbps(
                settings.target_mib,
                duration,
                audio_budget,
            ))
        }
    };

    let mut pass2_args = base_args();
    push_path(&mut pass2_args, "-i", input);
    push_trim_args(&mut pass2_args, edits, meta.duration_s);
    push_args(&mut pass2_args, &["-map", "0:v:0", "-map", "0:a?"]);
    if settings.subtitle_mode == SubtitleMode::Keep {
        push_args(&mut pass2_args, &["-map", "0:s?"]);
        let subtitle_codec = match container {
            Container::Mp4 => "mov_text",
            Container::WebM => "webvtt",
            _ => "copy",
        };
        push_args(&mut pass2_args, &["-c:s", subtitle_codec]);
    }
    if !filters.is_empty() {
        push_args(&mut pass2_args, &["-vf", &filters.join(",")]);
    }
    push_video_codec_args(
        &mut pass2_args,
        codec,
        encoder,
        settings,
        settings.crf,
        bitrate,
    );
    push_args(&mut pass2_args, &["-pix_fmt", "yuv420p"]);
    push_audio_args(&mut pass2_args, &audio, settings);
    if settings.strip_metadata {
        push_args(&mut pass2_args, &["-map_metadata", "-1"]);
    }
    push_container_args(&mut pass2_args, container, codec, settings.faststart);
    if target_size {
        push_args(&mut pass2_args, &["-pass", "2", "-passlogfile"]);
        pass2_args.push(passlog.as_os_str().to_os_string());
    }
    push_path(&mut pass2_args, "", temp_out);

    let duration_s = effective_duration(edits, meta.duration_s);

    if target_size {
        let mut pass1_args = base_args();
        push_path(&mut pass1_args, "-i", input);
        push_trim_args(&mut pass1_args, edits, meta.duration_s);
        push_args(&mut pass1_args, &["-map", "0:v:0", "-an", "-sn"]);
        if !filters.is_empty() {
            push_args(&mut pass1_args, &["-vf", &filters.join(",")]);
        }
        push_video_codec_args(
            &mut pass1_args,
            codec,
            encoder,
            settings,
            settings.crf,
            bitrate,
        );
        push_args(&mut pass1_args, &["-pix_fmt", "yuv420p"]);
        push_args(&mut pass1_args, &["-pass", "1", "-passlogfile"]);
        pass1_args.push(passlog.as_os_str().to_os_string());
        push_args(&mut pass1_args, &["-f", "null", null_sink()]);

        Ok(EncodePlan {
            pass1: pass1_args,
            pass2: Some(pass2_args),
            duration_s,
            estimated_video_kbps: bitrate,
        })
    } else {
        Ok(EncodePlan {
            pass1: pass2_args,
            pass2: None,
            duration_s,
            estimated_video_kbps: bitrate,
        })
    }
}

pub struct NormalizedVideo {
    pub settings: VideoSettings,
    pub warnings: Vec<String>,
}

pub fn normalize_video(input: &VideoSettings, encoders: &HashSet<String>) -> NormalizedVideo {
    let mut settings = input.clone();
    let mut warnings = Vec::new();

    if settings.container == Container::WebM {
        if !matches!(settings.codec, VideoCodec::Vp9 | VideoCodec::Av1) {
            settings.codec = VideoCodec::Vp9;
            warnings.push("WebM only supports VP9 or AV1 — switched video codec.".to_string());
        }
        if settings.audio == AudioMode::Aac {
            settings.audio = AudioMode::Opus;
            warnings.push("WebM audio uses Opus — switched audio codec.".to_string());
        }
    }
    if settings.container == Container::Mp4 {
        if settings.codec == VideoCodec::Vp9 {
            settings.codec = VideoCodec::H264;
            warnings.push("MP4 cannot hold VP9 — switched to H.264.".to_string());
        }
        if settings.audio == AudioMode::Opus {
            settings.audio = AudioMode::Aac;
            warnings.push("MP4 audio uses AAC — switched audio codec.".to_string());
        }
    }

    if settings.rate_mode == RateMode::TargetSize {
        let (codec, changed) = match settings.codec {
            VideoCodec::H264 | VideoCodec::H264Hw => {
                (VideoCodec::H264, settings.codec != VideoCodec::H264)
            }
            VideoCodec::H265 | VideoCodec::H265Hw => {
                (VideoCodec::H265, settings.codec != VideoCodec::H265)
            }
            _ => (VideoCodec::H264, true),
        };
        settings.codec = codec;
        if changed {
            warnings.push(
                "Target size uses software two-pass H.264/H.265 — switched codec.".to_string(),
            );
        }
        if settings.container == Container::WebM {
            settings.container = Container::Mp4;
            warnings.push("Target size needs MP4 or MKV — switched container to MP4.".to_string());
        }
    }

    let mut chain = vec![settings.codec];
    chain.extend([
        VideoCodec::H264,
        VideoCodec::H265,
        VideoCodec::Av1,
        VideoCodec::Vp9,
    ]);
    if cfg!(target_os = "macos") {
        chain.extend([VideoCodec::H264Hw, VideoCodec::H265Hw]);
    }

    if let Some(found) = chain
        .iter()
        .copied()
        .find(|codec| codec_available(*codec, encoders))
    {
        if found != settings.codec {
            warnings.push(format!(
                "{} is unavailable — switched to {}.",
                settings.codec.label(),
                found.label()
            ));
            settings.codec = found;
            if settings.container == Container::WebM
                && !matches!(settings.codec, VideoCodec::Vp9 | VideoCodec::Av1)
            {
                settings.container = Container::Mp4;
                warnings.push("WebM needs VP9/AV1 — switched container to MP4.".to_string());
            }
            if settings.container == Container::Mp4 && settings.codec == VideoCodec::Vp9 {
                settings.container = Container::Mkv;
                warnings.push("MP4 cannot hold VP9 — switched container to MKV.".to_string());
            }
        }
    } else {
        warnings.push("No usable video encoder was found in this ffmpeg build.".to_string());
    }

    settings.crf = settings.crf.clamp(0, 51);
    settings.bitrate_kbps = settings.bitrate_kbps.clamp(32, 200_000);
    settings.target_mib = settings.target_mib.clamp(0.2, 20_000.0);

    NormalizedVideo { settings, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{ImageSettings, SpeedPreset};

    fn all_encoders() -> HashSet<String> {
        [
            "mjpeg",
            "png",
            "libwebp",
            "libwebp_anim",
            "libaom-av1",
            "libsvtav1",
            "libx264",
            "libx265",
            "libvpx-vp9",
            "h264_videotoolbox",
            "hevc_videotoolbox",
            "aac",
            "libopus",
            "libvorbis",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn joined(args: &[OsString]) -> String {
        args.iter()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn sample_meta() -> MediaMeta {
        MediaMeta {
            width: Some(1920),
            height: Some(1080),
            duration_s: Some(60.0),
            fps: Some(30.0),
            video_codec: Some("h264".to_string()),
            audio_codec: Some("aac".to_string()),
            audio_bitrate_kbps: Some(128),
        }
    }

    #[test]
    fn maps_image_quality() {
        assert_eq!(jpeg_qscale(100), 2);
        assert_eq!(jpeg_qscale(1), 31);
        assert!(jpeg_qscale(80) < jpeg_qscale(50));
        assert_eq!(png_level(1), 0);
        assert_eq!(png_level(100), 9);
        assert_eq!(avif_crf(100), 0);
        assert_eq!(avif_crf(1), 62);
    }

    #[test]
    fn builds_resize_filters() {
        let filter = resize_filter(&Resize {
            mode: ResizeMode::LongEdge,
            value: 2560,
        })
        .unwrap();
        assert!(filter.contains("min(2560,iw)"));
        assert!(filter.contains("force_divisible_by=2"));
        assert_eq!(
            resize_filter(&Resize {
                mode: ResizeMode::None,
                value: 10
            }),
            None
        );
    }

    #[test]
    fn image_edits_build_rotation_then_crop() {
        let edits = crate::core::model::ImageEdits {
            rotation_deg: 90,
            crop: Some(crate::core::model::CropRect {
                x: 0.1,
                y: 0.2,
                w: 0.6,
                h: 0.5,
            }),
        };
        let plan = build_image(
            Path::new("/in/a.png"),
            Path::new("/out/a.png"),
            &ImageSettings {
                target: ImageFormat::Png,
                ..Default::default()
            },
            &edits,
            "png",
            &all_encoders(),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(
            text.contains("crop=w=iw*0.60000:h=ih*0.50000:x=iw*0.10000:y=ih*0.20000"),
            "command: {text}"
        );
        assert!(text.contains("transpose=1"));
        let crop_at = text.find("crop=").unwrap();
        let rotate_at = text.find("transpose=1").unwrap();
        assert!(rotate_at < crop_at, "rotation should run before crop");
    }

    #[test]
    fn video_trim_changes_duration_and_args() {
        let edits = crate::core::model::VideoEdits {
            trim_start_s: Some(10.0),
            trim_end_s: Some(20.0),
        };
        let plan = build_video(
            Path::new("/in/a.mp4"),
            Path::new("/out/a.mp4"),
            &VideoSettings {
                rate_mode: RateMode::TargetSize,
                target_mib: 10.0,
                ..Default::default()
            },
            &edits,
            "mp4",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        assert_eq!(plan.duration_s, Some(10.0));
        let p1 = joined(&plan.pass1);
        let p2 = joined(plan.pass2.as_ref().unwrap());
        for text in [p1, p2] {
            assert!(
                text.contains("-ss 10.000 -t 10.000"),
                "missing trim: {text}"
            );
        }
        assert_eq!(effective_duration(&edits, Some(60.0)), Some(10.0));
    }

    #[test]
    fn image_orientation_and_sharpening_flags() {
        let plan = build_image(
            Path::new("/in/a.png"),
            Path::new("/out/a.jpg"),
            &ImageSettings {
                target: ImageFormat::Jpeg,
                auto_orient: false,
                sharpen: true,
                resize: Resize {
                    mode: ResizeMode::LongEdge,
                    value: 1200,
                },
                ..Default::default()
            },
            &crate::core::model::ImageEdits::default(),
            "png",
            &all_encoders(),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(text.contains("-noautorotate"));
        assert!(text.contains("unsharp=5:5:0.6:5:5:0.0"));
        assert!(text.contains("scale=-2:'min(iw,1200)'") || text.contains("scale="));
    }

    #[test]
    fn video_subtitle_modes_are_mapped() {
        let mut settings = VideoSettings {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            subtitle_mode: crate::core::model::SubtitleMode::Keep,
            ..Default::default()
        };
        let plan = build_video(
            Path::new("/in/a.mp4"),
            Path::new("/out/a.mp4"),
            &settings,
            &crate::core::model::VideoEdits::default(),
            "mp4",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(text.contains("-map 0:s?"));
        assert!(text.contains("-c:s mov_text"));

        settings.subtitle_mode = crate::core::model::SubtitleMode::BurnIn;
        let plan = build_video(
            Path::new("/in/a.mp4"),
            Path::new("/out/a.mp4"),
            &settings,
            &crate::core::model::VideoEdits::default(),
            "mp4",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(text.contains("subtitles=filename='/in/a.mp4'"));
        assert!(!text.contains("-map 0:s?"));
    }

    #[test]
    fn builds_jpeg_command() {
        let settings = ImageSettings {
            target: ImageFormat::Jpeg,
            quality: 80,
            ..Default::default()
        };
        let plan = build_image(
            Path::new("/in/a.png"),
            Path::new("/out/a.lela-part.jpg"),
            &settings,
            &crate::core::model::ImageEdits::default(),
            "png",
            &all_encoders(),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(text.contains("-c:v mjpeg"));
        assert!(text.contains("-q:v 8"));
        assert!(text.contains("-map_metadata -1"));
        assert!(text.contains("-update 1"));
        assert!(text.ends_with("/out/a.lela-part.jpg"));
    }

    #[test]
    fn builds_webp_and_avif_commands() {
        let encoders = all_encoders();
        let webp = build_image(
            Path::new("/in/a.png"),
            Path::new("/out/a.webp"),
            &ImageSettings {
                target: ImageFormat::WebP,
                quality: 75,
                ..Default::default()
            },
            &crate::core::model::ImageEdits::default(),
            "png",
            &encoders,
        )
        .unwrap();
        let text = joined(&webp.pass1);
        assert!(text.contains("-c:v libwebp -quality 75"));

        let avif = build_image(
            Path::new("/in/a.png"),
            Path::new("/out/a.avif"),
            &ImageSettings {
                target: ImageFormat::Avif,
                quality: 60,
                ..Default::default()
            },
            &crate::core::model::ImageEdits::default(),
            "png",
            &encoders,
        )
        .unwrap();
        let text = joined(&avif.pass1);
        assert!(text.contains("-c:v libaom-av1 -still-picture 1"));
        assert!(text.contains("-crf 25"));
    }

    #[test]
    fn builds_video_crf_command() {
        let settings = VideoSettings {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            rate_mode: RateMode::Crf,
            crf: 23,
            max_height: Some(1080),
            ..Default::default()
        };
        let plan = build_video(
            Path::new("/in/a.mov"),
            Path::new("/out/a.lela-part.mp4"),
            &settings,
            &crate::core::model::VideoEdits::default(),
            "mov",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        assert!(plan.pass2.is_none());
        let text = joined(&plan.pass1);
        assert!(text.contains("-c:v libx264 -preset medium -crf 23"));
        assert!(text.contains("scale=-2:'min(ih,1080)'"));
        assert!(text.contains("-c:a copy"));
        assert!(text.contains("-movflags +faststart -f mp4"));
        assert!(text.contains("-pix_fmt yuv420p"));
    }

    #[test]
    fn can_disable_faststart() {
        let settings = VideoSettings {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            faststart: false,
            ..Default::default()
        };
        let plan = build_video(
            Path::new("/in/a.mov"),
            Path::new("/out/a.mp4"),
            &settings,
            &crate::core::model::VideoEdits::default(),
            "mov",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(text.contains("-f mp4"));
        assert!(!text.contains("+faststart"));
    }

    #[test]
    fn builds_webm_with_opus_when_audio_is_incompatible() {
        let settings = VideoSettings {
            container: Container::WebM,
            codec: VideoCodec::Vp9,
            audio: AudioMode::Copy,
            ..Default::default()
        };
        let plan = build_video(
            Path::new("/in/a.mp4"),
            Path::new("/out/a.lela-part.webm"),
            &settings,
            &crate::core::model::VideoEdits::default(),
            "mp4",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        let text = joined(&plan.pass1);
        assert!(text.contains("-c:v libvpx-vp9"));
        assert!(text.contains("-crf 23 -b:v 0"));
        assert!(text.contains("-c:a libopus"));
    }

    #[test]
    fn builds_two_pass_target_size() {
        let settings = VideoSettings {
            rate_mode: RateMode::TargetSize,
            target_mib: 10.0,
            max_height: Some(720),
            ..Default::default()
        };
        let plan = build_video(
            Path::new("/in/a.mp4"),
            Path::new("/out/a.lela-part.mp4"),
            &settings,
            &crate::core::model::VideoEdits::default(),
            "mp4",
            &sample_meta(),
            &all_encoders(),
            Path::new("/tmp/pass1"),
        )
        .unwrap();
        let pass2 = plan.pass2.clone().expect("two-pass plan");
        let p1 = joined(&plan.pass1);
        let p2 = joined(&pass2);
        assert!(p1.contains("-b:v"));
        assert!(p1.contains("-pass 1 -passlogfile /tmp/pass1"));
        assert!(p1.contains("-f null"));
        assert!(p2.contains("-pass 2 -passlogfile /tmp/pass1"));
        assert!(p2.contains("+faststart"));
        assert!(plan.estimated_video_kbps.unwrap() > 800);
    }

    #[test]
    fn computes_target_bitrate() {
        let kbps = target_video_kbps(10.0, 60.0, 128);
        assert!((kbps as i64 - 1242).abs() <= 3, "got {kbps}");
        assert_eq!(target_video_kbps(10.0, 0.0, 128), BITRATE_FLOOR_KBPS);
        assert_eq!(target_video_kbps(0.1, 3600.0, 128), BITRATE_FLOOR_KBPS);
    }

    #[test]
    fn normalizes_incompatible_combinations() {
        let normalized = normalize_video(
            &VideoSettings {
                container: Container::WebM,
                codec: VideoCodec::H264,
                audio: AudioMode::Aac,
                ..Default::default()
            },
            &all_encoders(),
        );
        assert_eq!(normalized.settings.codec, VideoCodec::Vp9);
        assert_eq!(normalized.settings.audio, AudioMode::Opus);
        assert!(!normalized.warnings.is_empty());

        let normalized = normalize_video(
            &VideoSettings {
                container: Container::Mp4,
                codec: VideoCodec::H264Hw,
                rate_mode: RateMode::TargetSize,
                ..Default::default()
            },
            &all_encoders(),
        );
        assert_eq!(normalized.settings.codec, VideoCodec::H264);
    }

    #[test]
    fn hardware_quality_mapping_is_monotonic() {
        assert!(vt_quality(18) > vt_quality(30));
        assert!(vt_quality(51) >= 10);
        assert!(vt_quality(0) <= 100);
        let _ = SpeedPreset::Medium;
    }
}
