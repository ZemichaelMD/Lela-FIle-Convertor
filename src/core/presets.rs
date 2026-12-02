use serde::{Deserialize, Serialize};

use crate::core::model::{
    AudioMode, Container, ImageFormat, ImageSettings, RateMode, Resize, ResizeMode, SpeedPreset,
    VideoCodec, VideoSettings,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PresetCategory {
    Images,
    Videos,
    #[default]
    Both,
}

impl PresetCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Images => "Photos",
            Self::Videos => "Videos",
            Self::Both => "All",
        }
    }

    pub fn includes_images(self) -> bool {
        matches!(self, Self::Images | Self::Both)
    }

    pub fn includes_videos(self) -> bool {
        matches!(self, Self::Videos | Self::Both)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    #[serde(default)]
    pub category: PresetCategory,
    pub images: ImageSettings,
    pub videos: VideoSettings,
}

impl Preset {
    pub fn summary(&self) -> String {
        match self.category {
            PresetCategory::Images => image_summary(&self.images),
            PresetCategory::Videos => video_summary(&self.videos),
            PresetCategory::Both => {
                format!(
                    "{}  ·  {}",
                    image_summary(&self.images),
                    video_summary(&self.videos)
                )
            }
        }
    }
}

fn image_summary(images: &ImageSettings) -> String {
    let resize = match images.resize.mode {
        ResizeMode::None => String::new(),
        ResizeMode::LongEdge => format!(" · {} px", images.resize.value),
        ResizeMode::Width => format!(" · width {}", images.resize.value),
        ResizeMode::Height => format!(" · height {}", images.resize.value),
        ResizeMode::Percent => format!(" · {}%", images.resize.value),
    };
    format!(
        "{} {}%{}",
        images.effective_format("jpg").label(),
        images.quality,
        resize
    )
}

fn video_summary(videos: &VideoSettings) -> String {
    let rate = match videos.rate_mode {
        RateMode::Crf => format!("CRF {}", videos.crf),
        RateMode::Bitrate => format!("{} kbps", videos.bitrate_kbps),
        RateMode::TargetSize => format!("{:.1} MB", videos.target_mib),
    };
    let height = videos
        .max_height
        .map(|height| format!("{height}p"))
        .unwrap_or_else(|| "original".to_string());
    format!(
        "{} {} · {rate} · {height}",
        videos.container.label(),
        videos.codec.short_label()
    )
}

pub fn builtins() -> Vec<Preset> {
    vec![
        Preset {
            name: "Web photos".to_string(),
            category: PresetCategory::Images,
            images: ImageSettings {
                target: ImageFormat::WebP,
                quality: 80,
                resize: Resize {
                    mode: ResizeMode::LongEdge,
                    value: 2560,
                },
                ..Default::default()
            },
            videos: VideoSettings::default(),
        },
        Preset {
            name: "Archive photos".to_string(),
            category: PresetCategory::Images,
            images: ImageSettings {
                target: ImageFormat::Jpeg,
                quality: 95,
                keep_only_if_smaller: false,
                ..Default::default()
            },
            videos: VideoSettings::default(),
        },
        Preset {
            name: "Quick shrink".to_string(),
            category: PresetCategory::Images,
            images: ImageSettings {
                target: ImageFormat::Jpeg,
                quality: 70,
                resize: Resize {
                    mode: ResizeMode::LongEdge,
                    value: 1920,
                },
                ..Default::default()
            },
            videos: VideoSettings::default(),
        },
        Preset {
            name: "Web video".to_string(),
            category: PresetCategory::Videos,
            images: ImageSettings::default(),
            videos: VideoSettings {
                container: Container::Mp4,
                codec: VideoCodec::H264,
                rate_mode: RateMode::Crf,
                crf: 23,
                speed: SpeedPreset::Medium,
                max_height: Some(1080),
                audio: AudioMode::Copy,
                ..Default::default()
            },
        },
        Preset {
            name: "Discord 10 MB".to_string(),
            category: PresetCategory::Videos,
            images: ImageSettings::default(),
            videos: VideoSettings {
                container: Container::Mp4,
                codec: VideoCodec::H264,
                rate_mode: RateMode::TargetSize,
                target_mib: 10.0,
                speed: SpeedPreset::Medium,
                max_height: Some(1080),
                audio: AudioMode::Aac,
                audio_bitrate_kbps: 96,
                ..Default::default()
            },
        },
        Preset {
            name: "Archive video".to_string(),
            category: PresetCategory::Videos,
            images: ImageSettings::default(),
            videos: VideoSettings {
                container: Container::Mp4,
                codec: VideoCodec::H265,
                rate_mode: RateMode::Crf,
                crf: 20,
                speed: SpeedPreset::Slow,
                max_height: None,
                keep_only_if_smaller: false,
                ..Default::default()
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_named_and_categorized() {
        let presets = builtins();
        assert!(presets.iter().all(|preset| !preset.name.is_empty()));
        assert!(
            presets
                .iter()
                .any(|preset| preset.category == PresetCategory::Images)
        );
        assert!(
            presets
                .iter()
                .any(|preset| preset.category == PresetCategory::Videos)
        );
    }

    #[test]
    fn summaries_stay_short() {
        for preset in builtins() {
            assert!(preset.summary().len() < 80);
        }
    }
}
