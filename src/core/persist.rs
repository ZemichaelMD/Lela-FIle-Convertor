use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::model::{MediaEdits, Settings};
use crate::core::presets::{self, Preset};

const APP_DIR: &str = "LelaFileConvertor";

pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LELA_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    dirs::config_dir().map(|dir| dir.join(APP_DIR))
}

fn settings_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("settings.json"))
}

fn presets_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("presets.json"))
}

fn drafts_file() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("drafts.json"))
}

#[derive(Serialize, Deserialize)]
struct DraftRecord {
    path: PathBuf,
    edits: MediaEdits,
}

pub fn load_settings() -> (Settings, Option<String>) {
    let Some(path) = settings_file() else {
        return (Settings::default(), None);
    };
    if !path.exists() {
        return (Settings::default(), None);
    }
    match fs::read_to_string(&path) {
        Ok(text) => match parse_settings(&text) {
            Ok(mut settings) => {
                settings.clamp();
                (settings, None)
            }
            Err(error) => (
                Settings::default(),
                Some(format!(
                    "Settings could not be read and were reset: {error}"
                )),
            ),
        },
        Err(error) => (
            Settings::default(),
            Some(format!("Settings could not be read: {error}")),
        ),
    }
}

fn parse_settings(text: &str) -> Result<Settings, serde_json::Error> {
    let mut value: Value = serde_json::from_str(text)?;
    if let Some(legacy) = value.get("output").cloned() {
        for key in ["images", "videos"] {
            if let Some(section) = value.get_mut(key).and_then(Value::as_object_mut) {
                section.entry("output").or_insert_with(|| legacy.clone());
            }
        }
        if let Some(root) = value.as_object_mut() {
            root.remove("output");
        }
    }
    serde_json::from_value(value)
}

pub fn load_presets() -> (Vec<Preset>, Option<String>) {
    let builtins = presets::builtins();
    let Some(path) = presets_file() else {
        return (builtins, None);
    };
    if !path.exists() {
        return (builtins, None);
    }
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Vec<Preset>>(&text) {
            Ok(presets) => (normalize_presets(presets), None),
            Err(error) => (
                builtins,
                Some(format!("Presets could not be read: {error}")),
            ),
        },
        Err(error) => (
            builtins,
            Some(format!("Presets could not be read: {error}")),
        ),
    }
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    let path = settings_file().ok_or_else(|| "No config directory available".to_string())?;
    let json = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("Could not encode settings: {error}"))?;
    write_atomic(&path, &json)
}

pub fn load_drafts() -> (HashMap<PathBuf, MediaEdits>, Option<String>) {
    let Some(path) = drafts_file() else {
        return (HashMap::new(), None);
    };
    if !path.exists() {
        return (HashMap::new(), None);
    }
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Vec<DraftRecord>>(&text) {
            Ok(records) => {
                let drafts = records
                    .into_iter()
                    .map(|record| (record.path, record.edits.normalized()))
                    .filter(|(_, edits)| edits.is_edited())
                    .collect();
                (drafts, None)
            }
            Err(error) => (
                HashMap::new(),
                Some(format!("Edit drafts could not be read: {error}")),
            ),
        },
        Err(error) => (
            HashMap::new(),
            Some(format!("Edit drafts could not be read: {error}")),
        ),
    }
}

pub fn save_drafts(drafts: &HashMap<PathBuf, MediaEdits>) -> Result<(), String> {
    let path = drafts_file().ok_or_else(|| "No config directory available".to_string())?;
    let records: Vec<DraftRecord> = drafts
        .iter()
        .filter(|(_, edits)| edits.is_edited())
        .map(|(path, edits)| DraftRecord {
            path: path.clone(),
            edits: edits.clone(),
        })
        .collect();
    let json = serde_json::to_string_pretty(&records)
        .map_err(|error| format!("Could not encode edit drafts: {error}"))?;
    write_atomic(&path, &json)
}

fn normalize_presets(presets: Vec<Preset>) -> Vec<Preset> {
    let mut normalized = Vec::new();
    for preset in presets {
        if preset.category != crate::core::presets::PresetCategory::Both {
            normalized.push(preset);
            continue;
        }
        let mut photos = preset.clone();
        photos.category = crate::core::presets::PresetCategory::Images;
        photos.name = format!("{} (photos)", preset.name);
        let mut videos = preset;
        videos.category = crate::core::presets::PresetCategory::Videos;
        videos.name = format!("{} (video)", videos.name);
        normalized.push(photos);
        normalized.push(videos);
    }
    normalized
}

pub fn save_presets(presets: &[Preset]) -> Result<(), String> {
    let path = presets_file().ok_or_else(|| "No config directory available".to_string())?;
    let json = serde_json::to_string_pretty(presets)
        .map_err(|error| format!("Could not encode presets: {error}"))?;
    write_atomic(&path, &json)
}

fn write_atomic(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create config dir: {error}"))?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, contents).map_err(|error| format!("Could not write config: {error}"))?;
    fs::rename(&temp, path).map_err(|error| format!("Could not save config: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_roundtrip_fields() {
        let mut edits = MediaEdits::default();
        edits.image.rotation_deg = 90;
        edits.video.trim_start_s = Some(1.25);
        let record = DraftRecord {
            path: PathBuf::from("/tmp/clip.mp4"),
            edits: edits.clone(),
        };
        let json = serde_json::to_string(&vec![record]).unwrap();
        let parsed: Vec<DraftRecord> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed[0].edits, edits);
    }

    #[test]
    fn settings_roundtrip() {
        let mut settings = Settings::default();
        settings.images.quality = 77;
        settings.images.output.suffix = "_small".to_string();
        settings.videos.output.prefix = "web_".to_string();
        let json = serde_json::to_string(&settings).unwrap();
        let parsed = parse_settings(&json).unwrap();
        assert_eq!(parsed.images.quality, 77);
        assert_eq!(parsed.images.output.suffix, "_small");
        assert_eq!(parsed.videos.output.prefix, "web_");
    }

    #[test]
    fn splits_legacy_both_presets() {
        let mut preset = presets::builtins().remove(0);
        preset.name = "Old mixed".to_string();
        preset.category = crate::core::presets::PresetCategory::Both;
        let normalized = normalize_presets(vec![preset]);
        assert_eq!(normalized.len(), 2);
        assert_eq!(
            normalized[0].category,
            crate::core::presets::PresetCategory::Images
        );
        assert_eq!(
            normalized[1].category,
            crate::core::presets::PresetCategory::Videos
        );
        assert!(normalized[0].name.ends_with("(photos)"));
        assert!(normalized[1].name.ends_with("(video)"));
    }

    #[test]
    fn migrates_legacy_global_output() {
        let json = r#"{
            "images": {"quality": 70},
            "videos": {"crf": 28},
            "output": {"custom_dir": "/exports", "suffix": "-out", "preserve_structure": false, "on_exists": "Rename"},
            "theme": "Light"
        }"#;
        let settings = parse_settings(json).unwrap();
        assert_eq!(
            settings.images.output.custom_dir,
            Some(PathBuf::from("/exports"))
        );
        assert_eq!(settings.videos.output.suffix, "-out");
        assert!(!settings.videos.output.preserve_structure);
        assert_eq!(
            settings.images.output.on_exists,
            crate::core::model::Exists::Rename
        );
    }
}
