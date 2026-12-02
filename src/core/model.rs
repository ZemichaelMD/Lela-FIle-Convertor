use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    Video,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Video => "Video",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Image => "▣",
            Self::Video => "▶",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaMeta {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_s: Option<f64>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_bitrate_kbps: Option<u32>,
}

impl MediaMeta {
    pub fn from_dims(dims: Option<(u32, u32)>) -> Self {
        Self {
            width: dims.map(|d| d.0),
            height: dims.map(|d| d.1),
            ..Self::default()
        }
    }

    pub fn resolution(&self) -> Option<String> {
        match (self.width, self.height) {
            (Some(w), Some(h)) => Some(format!("{w}×{h}")),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum JobStatus {
    #[default]
    Pending,
    Queued,
    Running {
        progress: f32,
        speed: Option<f32>,
        pass: u8,
    },
    Done {
        out_size: u64,
    },
    Skipped {
        reason: String,
    },
    Failed {
        error: String,
    },
    Cancelled,
}

impl JobStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Done { .. } | Self::Skipped { .. } | Self::Failed { .. } | Self::Cancelled
        )
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Running { .. })
    }

    pub fn fraction(&self) -> f32 {
        match self {
            Self::Running { progress, .. } => *progress,
            Self::Done { .. } | Self::Skipped { .. } | Self::Failed { .. } | Self::Cancelled => 1.0,
            Self::Pending | Self::Queued => 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            x: 0.1,
            y: 0.1,
            w: 0.8,
            h: 0.8,
        }
    }
}

impl CropRect {
    pub fn clamped(self) -> Self {
        let mut rect = self;
        rect.w = rect.w.clamp(0.02, 1.0);
        rect.h = rect.h.clamp(0.02, 1.0);
        rect.x = rect.x.clamp(0.0, 1.0 - rect.w);
        rect.y = rect.y.clamp(0.0, 1.0 - rect.h);
        rect
    }

    pub fn is_identity(self) -> bool {
        self.x <= 0.0001 && self.y <= 0.0001 && self.w >= 0.9999 && self.h >= 0.9999
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageEdits {
    pub rotation_deg: u16,
    pub crop: Option<CropRect>,
}

impl ImageEdits {
    pub fn normalized(&self) -> Self {
        Self {
            rotation_deg: (self.rotation_deg / 90 * 90) % 360,
            crop: self
                .crop
                .map(CropRect::clamped)
                .filter(|rect| !rect.is_identity()),
        }
    }

    pub fn is_edited(&self) -> bool {
        !self.rotation_deg.is_multiple_of(360) || self.crop.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoEdits {
    pub trim_start_s: Option<f64>,
    pub trim_end_s: Option<f64>,
}

impl VideoEdits {
    pub fn normalized(&self) -> Self {
        let mut start = self.trim_start_s.map(|v| v.max(0.0));
        let mut end = self.trim_end_s.map(|v| v.max(0.0));
        if let (Some(s), Some(e)) = (start, end)
            && e <= s
        {
            end = Some(s + 0.05);
        }
        if start.is_some_and(|s| s <= 0.001) {
            start = None;
        }
        Self {
            trim_start_s: start,
            trim_end_s: end,
        }
    }

    pub fn is_edited(&self) -> bool {
        self.trim_start_s.is_some() || self.trim_end_s.is_some()
    }

    pub fn start(&self) -> f64 {
        self.trim_start_s.unwrap_or(0.0)
    }

    pub fn end(&self, duration: f64) -> f64 {
        self.trim_end_s
            .unwrap_or(duration)
            .clamp(self.start(), duration)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaEdits {
    pub image: ImageEdits,
    pub video: VideoEdits,
}

impl MediaEdits {
    pub fn normalized(&self) -> Self {
        Self {
            image: self.image.normalized(),
            video: self.video.normalized(),
        }
    }

    pub fn is_edited(&self) -> bool {
        self.image.is_edited() || self.video.is_edited()
    }
}

#[derive(Debug, Clone)]
pub struct FileItem {
    pub id: u64,
    pub path: PathBuf,
    /// Path relative to the scanned root, used when mirroring folder structure.
    pub rel: PathBuf,
    pub kind: MediaKind,
    pub sort_name: String,
    pub in_size: u64,
    pub meta: Option<MediaMeta>,
    pub status: JobStatus,
    pub selected: bool,
    pub marked: bool,
    pub allow_reconvert: bool,
    pub out_path: Option<PathBuf>,
}

impl FileItem {
    pub fn extension(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    pub fn display_name(&self) -> String {
        if !self.path.exists()
            && let Some(output) = &self.out_path
            && output.exists()
        {
            return output
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| output.display().to_string());
        }
        self.file_name()
    }

    pub fn parent_label(&self) -> String {
        self.path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    }

    pub fn rel_parent_label(&self) -> String {
        self.rel
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

impl ViewMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::List => Self::Grid,
            Self::Grid => Self::List,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ImageFormat {
    #[default]
    Keep,
    Jpeg,
    Png,
    WebP,
    Avif,
}

impl ImageFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep original",
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::WebP => "WebP",
            Self::Avif => "AVIF",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Avif => "avif",
        }
    }

    pub fn is_lossy(self) -> bool {
        matches!(self, Self::Jpeg | Self::WebP | Self::Avif)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ResizeMode {
    #[default]
    None,
    LongEdge,
    Width,
    Height,
    Percent,
}

impl ResizeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No resize",
            Self::LongEdge => "Fit long edge",
            Self::Width => "Fit width",
            Self::Height => "Fit height",
            Self::Percent => "Scale by percent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resize {
    pub mode: ResizeMode,
    pub value: u32,
}

impl Default for Resize {
    fn default() -> Self {
        Self {
            mode: ResizeMode::None,
            value: 2560,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageSettings {
    pub target: ImageFormat,
    pub quality: u8,
    pub resize: Resize,
    pub strip_metadata: bool,
    pub keep_only_if_smaller: bool,
    pub min_file_kb: u32,
    pub min_long_edge: u32,
    pub auto_orient: bool,
    pub sharpen: bool,
    pub output: OutputSettings,
}

impl Default for ImageSettings {
    fn default() -> Self {
        Self {
            target: ImageFormat::Keep,
            quality: 82,
            resize: Resize::default(),
            strip_metadata: true,
            keep_only_if_smaller: true,
            min_file_kb: 0,
            min_long_edge: 0,
            auto_orient: true,
            sharpen: false,
            output: OutputSettings::default(),
        }
    }
}

impl ImageSettings {
    pub fn ignore_reason(&self, in_size: u64, meta: Option<&MediaMeta>) -> Option<String> {
        if self.min_file_kb > 0 && in_size < u64::from(self.min_file_kb) * 1024 {
            return Some(format!(
                "Smaller than the minimum file size ({} KB)",
                self.min_file_kb
            ));
        }
        if self.min_long_edge > 0
            && let Some(edge) = meta.and_then(|meta| match (meta.width, meta.height) {
                (Some(width), Some(height)) => Some(width.max(height)),
                _ => None,
            })
            && edge < self.min_long_edge
        {
            return Some(format!(
                "Lower resolution than the minimum long edge ({} px)",
                self.min_long_edge
            ));
        }
        None
    }

    pub fn effective_format(&self, src_ext: &str) -> ImageFormat {
        match self.target {
            ImageFormat::Keep => match src_ext.to_ascii_lowercase().as_str() {
                "jpg" | "jpeg" => ImageFormat::Jpeg,
                "png" => ImageFormat::Png,
                "webp" => ImageFormat::WebP,
                "avif" => ImageFormat::Avif,
                "gif" => ImageFormat::WebP,
                "heic" | "heif" => ImageFormat::Jpeg,
                "bmp" | "tif" | "tiff" | "jxl" => ImageFormat::Png,
                _ => ImageFormat::Jpeg,
            },
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Container {
    Keep,
    #[default]
    Mp4,
    Mkv,
    WebM,
}

impl Container {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep original",
            Self::Mp4 => "MP4",
            Self::Mkv => "MKV",
            Self::WebM => "WebM",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Keep => "mp4",
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::WebM => "webm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VideoCodec {
    #[default]
    H264,
    H265,
    Av1,
    Vp9,
    H264Hw,
    H265Hw,
}

impl VideoCodec {
    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264 (libx264)",
            Self::H265 => "H.265 / HEVC (libx265)",
            Self::Av1 => "AV1",
            Self::Vp9 => "VP9",
            Self::H264Hw => "H.264 hardware (VideoToolbox)",
            Self::H265Hw => "HEVC hardware (VideoToolbox)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::H265 => "H.265 / HEVC",
            Self::Av1 => "AV1",
            Self::Vp9 => "VP9",
            Self::H264Hw => "H.264 (hardware)",
            Self::H265Hw => "HEVC (hardware)",
        }
    }

    pub fn is_hardware(self) -> bool {
        matches!(self, Self::H264Hw | Self::H265Hw)
    }

    pub fn software_equivalent(self) -> Self {
        match self {
            Self::H264Hw => Self::H264,
            Self::H265Hw => Self::H265,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SpeedPreset {
    Fastest,
    Fast,
    #[default]
    Medium,
    Slow,
    Slowest,
}

impl SpeedPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fastest => "Fastest",
            Self::Fast => "Fast",
            Self::Medium => "Balanced",
            Self::Slow => "Slow (smaller)",
            Self::Slowest => "Slowest (smallest)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RateMode {
    #[default]
    Crf,
    Bitrate,
    TargetSize,
}

impl RateMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Crf => "Quality (CRF)",
            Self::Bitrate => "Bitrate",
            Self::TargetSize => "Target file size",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioMode {
    #[default]
    Copy,
    Aac,
    Opus,
    None,
}

impl AudioMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copy original",
            Self::Aac => "AAC",
            Self::Opus => "Opus",
            Self::None => "Remove audio",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SubtitleMode {
    #[default]
    Strip,
    Keep,
    BurnIn,
}

impl SubtitleMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Strip => "Strip subtitles",
            Self::Keep => "Keep subtitle tracks",
            Self::BurnIn => "Burn subtitles into video",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub container: Container,
    pub codec: VideoCodec,
    pub rate_mode: RateMode,
    pub crf: u8,
    pub bitrate_kbps: u32,
    pub target_mib: f32,
    pub speed: SpeedPreset,
    pub max_height: Option<u32>,
    pub fps_cap: Option<u32>,
    pub audio: AudioMode,
    pub audio_bitrate_kbps: u32,
    pub strip_metadata: bool,
    pub keep_only_if_smaller: bool,
    pub min_file_kb: u32,
    pub min_duration_s: u32,
    pub subtitle_mode: SubtitleMode,
    pub faststart: bool,
    pub output: OutputSettings,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            rate_mode: RateMode::Crf,
            crf: 23,
            bitrate_kbps: 4000,
            target_mib: 10.0,
            speed: SpeedPreset::Medium,
            max_height: Some(1080),
            fps_cap: None,
            audio: AudioMode::Copy,
            audio_bitrate_kbps: 128,
            strip_metadata: false,
            keep_only_if_smaller: true,
            min_file_kb: 0,
            min_duration_s: 0,
            subtitle_mode: SubtitleMode::Strip,
            faststart: true,
            output: OutputSettings::default(),
        }
    }
}

impl VideoSettings {
    pub fn ignore_reason(&self, in_size: u64, meta: Option<&MediaMeta>) -> Option<String> {
        if self.min_file_kb > 0 && in_size < u64::from(self.min_file_kb) * 1024 {
            return Some(format!(
                "Smaller than the minimum file size ({} KB)",
                self.min_file_kb
            ));
        }
        if self.min_duration_s > 0
            && let Some(duration) = meta.and_then(|meta| meta.duration_s)
            && duration < f64::from(self.min_duration_s)
        {
            return Some(format!(
                "Shorter than the minimum duration ({} s)",
                self.min_duration_s
            ));
        }
        None
    }

    pub fn effective_container(&self, src_ext: &str) -> Container {
        match self.container {
            Container::Keep => match src_ext.to_ascii_lowercase().as_str() {
                "webm" if matches!(self.codec, VideoCodec::Vp9 | VideoCodec::Av1) => {
                    Container::WebM
                }
                "mkv" => Container::Mkv,
                _ => Container::Mp4,
            },
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Exists {
    #[default]
    Skip,
    Overwrite,
    Rename,
}

impl Exists {
    pub fn label(self) -> &'static str {
        match self {
            Self::Skip => "Skip existing",
            Self::Overwrite => "Overwrite",
            Self::Rename => "Auto-rename",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputSettings {
    pub custom_dir: Option<PathBuf>,
    pub prefix: String,
    pub suffix: String,
    pub subfolder: String,
    pub preserve_structure: bool,
    pub on_exists: Exists,
    pub delete_original: bool,
    pub reuse_original_name: bool,
    pub preserve_timestamps: bool,
}

impl OutputSettings {
    pub fn clamp(&mut self) {
        self.prefix = crate::core::util::sanitize_suffix(&self.prefix);
        self.suffix = crate::core::util::sanitize_suffix(&self.suffix);
        self.subfolder = crate::core::util::sanitize_subfolder_text(&self.subfolder);
    }
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            custom_dir: None,
            prefix: String::new(),
            suffix: "_min".to_string(),
            subfolder: String::new(),
            preserve_structure: true,
            on_exists: Exists::Skip,
            delete_original: false,
            reuse_original_name: false,
            preserve_timestamps: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub images: ImageSettings,
    pub videos: VideoSettings,
    pub theme: ThemeMode,
    pub image_workers: usize,
    pub video_workers: usize,
    pub ffmpeg_dir: Option<PathBuf>,
    pub recursive: bool,
    pub show_details: bool,
    pub settings_open: bool,
    pub view_mode: ViewMode,
    pub name_column_width: f32,
    pub inspector_width: f32,
    pub settings_width: f32,
    pub photo_presets_open: bool,
    pub video_presets_open: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            images: ImageSettings::default(),
            videos: VideoSettings::default(),
            theme: ThemeMode::Dark,
            image_workers: 4,
            video_workers: 1,
            ffmpeg_dir: None,
            recursive: false,
            show_details: true,
            settings_open: true,
            view_mode: ViewMode::List,
            name_column_width: 160.0,
            inspector_width: 300.0,
            settings_width: 300.0,
            photo_presets_open: false,
            video_presets_open: false,
        }
    }
}

impl Settings {
    pub fn clamp(&mut self) {
        self.image_workers = self.image_workers.clamp(1, 16);
        self.video_workers = self.video_workers.clamp(1, 8);
        self.inspector_width = self.inspector_width.clamp(280.0, 760.0);
        self.settings_width = self.settings_width.clamp(260.0, 520.0);
        self.name_column_width = self.name_column_width.clamp(100.0, 600.0);
        self.images.quality = self.images.quality.clamp(1, 100);
        self.images.min_file_kb = self.images.min_file_kb.min(2_000_000);
        self.images.min_long_edge = self.images.min_long_edge.min(20_000);
        if self.images.resize.mode == ResizeMode::Percent {
            self.images.resize.value = self.images.resize.value.clamp(5, 100);
        } else {
            self.images.resize.value = self.images.resize.value.clamp(16, 16384);
        }
        self.videos.crf = self.videos.crf.clamp(0, 51);
        self.videos.bitrate_kbps = self.videos.bitrate_kbps.clamp(32, 200_000);
        self.videos.target_mib = self.videos.target_mib.clamp(0.2, 20_000.0);
        self.videos.audio_bitrate_kbps = self.videos.audio_bitrate_kbps.clamp(32, 512);
        self.videos.min_file_kb = self.videos.min_file_kb.min(10_000_000);
        self.videos.min_duration_s = self.videos.min_duration_s.min(86_400);
        if let Some(fps) = self.videos.fps_cap {
            self.videos.fps_cap = Some(fps.clamp(1, 240));
        }
        if let Some(height) = self.videos.max_height {
            self.videos.max_height = Some(height.clamp(120, 4320));
        }
        self.name_column_width = self.name_column_width.clamp(160.0, 1400.0);
        self.images.output.clamp();
        self.videos.output.clamp();
        if !self.images.output.delete_original {
            self.images.output.reuse_original_name = false;
        }
        if !self.videos.output.delete_original {
            self.videos.output.reuse_original_name = false;
        }
    }
}

pub fn relative_label(path: &Path) -> String {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_images_below_thresholds() {
        let settings = ImageSettings {
            min_file_kb: 100,
            min_long_edge: 640,
            ..Default::default()
        };
        let large = MediaMeta {
            width: Some(1280),
            height: Some(800),
            ..Default::default()
        };
        let small = MediaMeta {
            width: Some(320),
            height: Some(200),
            ..Default::default()
        };
        assert!(settings.ignore_reason(200 * 1024, Some(&large)).is_none());
        assert!(settings.ignore_reason(50 * 1024, Some(&large)).is_some());
        assert!(settings.ignore_reason(200 * 1024, None).is_none());
        assert!(settings.ignore_reason(200 * 1024, Some(&small)).is_some());
        let resolution_only = ImageSettings {
            min_file_kb: 0,
            min_long_edge: 640,
            ..Default::default()
        };
        assert!(resolution_only.ignore_reason(0, Some(&small)).is_some());
        assert!(resolution_only.ignore_reason(0, Some(&large)).is_none());
    }

    #[test]
    fn skips_videos_below_thresholds() {
        let settings = VideoSettings {
            min_file_kb: 100,
            min_duration_s: 5,
            ..Default::default()
        };
        let long = MediaMeta {
            duration_s: Some(12.0),
            ..Default::default()
        };
        let short = MediaMeta {
            duration_s: Some(2.0),
            ..Default::default()
        };
        assert!(settings.ignore_reason(200 * 1024, Some(&long)).is_none());
        assert!(settings.ignore_reason(50 * 1024, Some(&long)).is_some());
        assert!(settings.ignore_reason(200 * 1024, Some(&short)).is_some());
        assert!(settings.ignore_reason(200 * 1024, None).is_none());
    }

    #[test]
    fn keep_container_respects_codec_compatibility() {
        let h264 = VideoSettings {
            container: Container::Keep,
            codec: VideoCodec::H264,
            ..Default::default()
        };
        assert_eq!(h264.effective_container("webm"), Container::Mp4);
        assert_eq!(h264.effective_container("mkv"), Container::Mkv);
        assert_eq!(h264.effective_container("mov"), Container::Mp4);

        let vp9 = VideoSettings {
            container: Container::Keep,
            codec: VideoCodec::Vp9,
            ..Default::default()
        };
        assert_eq!(vp9.effective_container("webm"), Container::WebM);
    }

    #[test]
    fn reuse_names_requires_delete_originals() {
        let mut settings = Settings::default();
        assert!(settings.images.output.preserve_timestamps);
        assert!(!settings.images.output.reuse_original_name);
        settings.images.output.reuse_original_name = true;
        settings.images.output.delete_original = false;
        settings.clamp();
        assert!(!settings.images.output.reuse_original_name);

        settings.images.output.delete_original = true;
        settings.images.output.reuse_original_name = true;
        settings.clamp();
        assert!(settings.images.output.reuse_original_name);
    }

    #[test]
    fn keep_image_format_maps_exotic_inputs() {
        let settings = ImageSettings::default();
        assert_eq!(settings.effective_format("heic"), ImageFormat::Jpeg);
        assert_eq!(settings.effective_format("gif"), ImageFormat::WebP);
        assert_eq!(settings.effective_format("tiff"), ImageFormat::Png);
        assert_eq!(settings.effective_format("webp"), ImageFormat::WebP);
    }
}
