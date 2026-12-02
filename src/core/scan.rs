use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::core::model::{MediaKind, MediaMeta};

pub const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "avif", "gif", "bmp", "tif", "tiff", "heic", "heif",
];

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "m4v", "mkv", "avi", "wmv", "webm", "flv", "mpg", "mpeg", "ts", "m2ts", "3gp",
    "ogv",
];

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub path: PathBuf,
    pub rel: PathBuf,
    pub kind: MediaKind,
    pub size: u64,
    pub meta: MediaMeta,
}

pub fn classify(path: &Path) -> Option<MediaKind> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())?;
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        Some(MediaKind::Image)
    } else if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        Some(MediaKind::Video)
    } else {
        None
    }
}

pub fn scan_folder(root: &Path, recursive: bool) -> Vec<ScannedFile> {
    let max_depth = if recursive { usize::MAX } else { 1 };
    let mut files = Vec::new();

    for entry in WalkDir::new(root)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0 || !entry.file_name().to_string_lossy().starts_with('.')
        })
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(kind) = classify(path) else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| path.to_path_buf());
        files.push(build_scanned(
            path.to_path_buf(),
            rel,
            kind,
            entry.metadata().ok(),
        ));
    }

    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    files
}

pub fn scan_one(path: &Path) -> Option<ScannedFile> {
    if !path.is_file() {
        return None;
    }
    let kind = classify(path)?;
    let rel = path
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| path.to_path_buf());
    Some(build_scanned(
        path.to_path_buf(),
        rel,
        kind,
        std::fs::metadata(path).ok(),
    ))
}

fn build_scanned(
    path: PathBuf,
    rel: PathBuf,
    kind: MediaKind,
    metadata: Option<std::fs::Metadata>,
) -> ScannedFile {
    let size = metadata.map(|m| m.len()).unwrap_or(0);
    let dims = if kind == MediaKind::Image {
        image::image_dimensions(&path).ok()
    } else {
        None
    };
    ScannedFile {
        path,
        rel,
        kind,
        size,
        meta: MediaMeta::from_dims(dims),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_media() {
        assert_eq!(classify(Path::new("a.JPG")), Some(MediaKind::Image));
        assert_eq!(classify(Path::new("a.HEIC")), Some(MediaKind::Image));
        assert_eq!(classify(Path::new("a.heif")), Some(MediaKind::Image));
        assert_eq!(classify(Path::new("a.mp4")), Some(MediaKind::Video));
        assert_eq!(classify(Path::new("a.txt")), None);
    }
}
