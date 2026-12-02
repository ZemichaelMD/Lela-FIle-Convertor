use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::core::model::{ImageFormat, MediaKind, OutputSettings, Settings};

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "—".to_string();
    }
    let total = seconds.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_speed(speed: Option<f32>) -> String {
    match speed {
        Some(s) if s > 0.0 => format!("{s:.1}×"),
        _ => String::new(),
    }
}

pub fn savings_percent(in_size: u64, out_size: u64) -> f64 {
    if in_size == 0 {
        return 0.0;
    }
    (in_size as f64 - out_size as f64) / in_size as f64 * 100.0
}

pub fn sanitize_suffix(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '\0'))
        .filter(|c| !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    trimmed.chars().take(48).collect()
}

pub fn sanitize_subfolder_text(input: &str) -> String {
    input
        .split(['/', '\\'])
        .filter_map(|part| {
            let part = sanitize_suffix(part);
            let part = part.trim();
            (!part.is_empty() && part != "." && part != "..").then(|| part.to_string())
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub fn sanitize_subfolder(input: &str) -> PathBuf {
    sanitize_subfolder_text(input)
        .split('/')
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn output_settings(
    settings: &Settings,
    kind: MediaKind,
) -> &crate::core::model::OutputSettings {
    match kind {
        MediaKind::Image => &settings.images.output,
        MediaKind::Video => &settings.videos.output,
    }
}

pub fn looks_like_output(output: &OutputSettings, path: &Path, rel: &Path) -> bool {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy())
        .unwrap_or_default();
    let prefix = sanitize_suffix(&output.prefix);
    let suffix = sanitize_suffix(&output.suffix);
    if !prefix.is_empty() && stem.starts_with(&prefix) {
        return true;
    }
    if !suffix.is_empty() && stem.ends_with(&suffix) {
        return true;
    }
    let subfolder = sanitize_subfolder(&output.subfolder);
    if !subfolder.as_os_str().is_empty() {
        let expected: Vec<String> = subfolder
            .components()
            .map(|part| part.as_os_str().to_string_lossy().to_string())
            .collect();
        if !expected.is_empty()
            && let Some(parent) = rel.parent()
        {
            let actual: Vec<String> = parent
                .components()
                .map(|part| part.as_os_str().to_string_lossy().to_string())
                .collect();
            if actual
                .windows(expected.len())
                .any(|window| window == expected.as_slice())
            {
                return true;
            }
        }
    }
    false
}

pub fn finalize_deleted_original(
    source: &Path,
    output: &Path,
    reuse_original_name: bool,
) -> Result<PathBuf, String> {
    if paths_equal(source, output) {
        return Err("Source and output are the same file".to_string());
    }
    if !output.exists() {
        return Err("Converted output is missing".to_string());
    }
    if !reuse_original_name {
        fs::remove_file(source).map_err(|error| format!("Could not delete original: {error}"))?;
        return Ok(output.to_path_buf());
    }
    let stem = source
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".to_string());
    let ext = output
        .extension()
        .map(|ext| ext.to_string_lossy().to_string())
        .unwrap_or_default();
    let file_name = if ext.is_empty() {
        stem
    } else {
        format!("{stem}.{ext}")
    };
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let desired = parent.join(file_name);
    if desired == output {
        fs::remove_file(source).map_err(|error| format!("Could not delete original: {error}"))?;
        return Ok(output.to_path_buf());
    }
    if desired.exists() && !paths_equal(&desired, source) {
        return Err(format!(
            "Cannot reuse original name because {} already exists",
            desired.display()
        ));
    }
    if paths_equal(&desired, source) {
        let backup = unique_path(&source.with_file_name(format!(
                ".lela-source-{}",
                source
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "source".to_string())
            )));
        fs::rename(source, &backup)
            .map_err(|error| format!("Could not stage original for replacement: {error}"))?;
        if let Err(error) = fs::rename(output, &desired) {
            let _ = fs::rename(&backup, source);
            return Err(format!("Could not rename output to original name: {error}"));
        }
        let _ = fs::remove_file(&backup);
        Ok(desired)
    } else {
        fs::rename(output, &desired)
            .map_err(|error| format!("Could not rename output to original name: {error}"))?;
        if let Err(error) = fs::remove_file(source) {
            let _ = fs::rename(&desired, output);
            return Err(format!("Could not delete original: {error}"));
        }
        Ok(desired)
    }
}

pub fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn same_output_format(input: &Path, output: &Path) -> bool {
    let input = extension_of(input);
    let output = extension_of(output);
    input == output
        || matches!(
            (input.as_str(), output.as_str()),
            ("jpeg", "jpg") | ("jpg", "jpeg") | ("tif", "tiff") | ("tiff", "tif")
        )
}

pub fn output_extension(kind: MediaKind, src_ext: &str, settings: &Settings) -> String {
    match kind {
        MediaKind::Image => settings
            .images
            .effective_format(src_ext)
            .extension()
            .to_string(),
        MediaKind::Video => settings
            .videos
            .effective_container(src_ext)
            .extension()
            .to_string(),
    }
}

pub fn derive_output_path(
    input: &Path,
    rel: &Path,
    kind: MediaKind,
    settings: &Settings,
) -> PathBuf {
    let src_ext = extension_of(input);
    let ext = output_extension(kind, &src_ext, settings);
    let output = output_settings(settings, kind);
    let prefix = sanitize_suffix(&output.prefix);
    let suffix = sanitize_suffix(&output.suffix);
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "output".to_string());
    let mut stem = stem;
    if !prefix.is_empty() && !stem.starts_with(&prefix) {
        stem = format!("{prefix}{stem}");
    }
    if !suffix.is_empty() && !stem.ends_with(&suffix) {
        stem = format!("{stem}{suffix}");
    }
    let file_name = format!("{stem}.{ext}");
    let subfolder = sanitize_subfolder(&output.subfolder);

    match &output.custom_dir {
        Some(root) => {
            let mut dir = root.clone();
            if !subfolder.as_os_str().is_empty() {
                dir = dir.join(&subfolder);
            }
            if output.preserve_structure
                && let Some(parent) = rel.parent().filter(|p| !p.as_os_str().is_empty())
            {
                dir = dir.join(parent);
            }
            dir.join(file_name)
        }
        None => {
            let base = input
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            base.join(subfolder).join(file_name)
        }
    }
}

pub fn temp_path(final_out: &Path) -> PathBuf {
    let stem = final_out
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".to_string());
    let name = match final_out.extension() {
        Some(ext) => format!("{stem}.lela-part.{}", ext.to_string_lossy()),
        None => format!("{stem}.lela-part"),
    };
    final_out.with_file_name(name)
}

pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".to_string());
    let ext = path.extension().map(|e| e.to_string_lossy().to_string());
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    for i in 1..=9999 {
        let name = match &ext {
            Some(ext) => format!("{stem}-{i}.{ext}"),
            None => format!("{stem}-{i}"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem}-{}", std::process::id()))
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

pub fn example_output_name(kind: MediaKind, settings: &Settings) -> String {
    let ext = output_extension(kind, "png", settings);
    let output = output_settings(settings, kind);
    format!(
        "{}IMG_1234{}.{ext}",
        sanitize_suffix(&output.prefix),
        sanitize_suffix(&output.suffix)
    )
}

pub fn image_quality_hint(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "100 = near-lossless, 75–85 is a good web default",
        ImageFormat::Png => "Only affects compression effort (lossless output)",
        ImageFormat::WebP => "80 is visually close to the original for most photos",
        ImageFormat::Avif => "60–70 usually matches JPEG 85 at a much smaller size",
        ImageFormat::Keep => "Re-encodes in the original format",
    }
}

pub fn copy_modified_times(source: &Path, output: &Path) -> Result<(), String> {
    let metadata = fs::metadata(source)
        .map_err(|error| format!("Could not read source timestamps: {error}"))?;
    let mut times = fs::FileTimes::new();
    if let Ok(modified) = metadata.modified() {
        times = times.set_modified(modified);
    }
    if let Ok(accessed) = metadata.accessed() {
        times = times.set_accessed(accessed);
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .open(output)
        .map_err(|error| format!("Could not open output for timestamps: {error}"))?;
    file.set_times(times)
        .map_err(|error| format!("Could not preserve timestamps: {error}"))?;
    #[cfg(target_os = "macos")]
    preserve_creation_time(source, output);
    Ok(())
}

#[cfg(target_os = "macos")]
fn preserve_creation_time(source: &Path, output: &Path) {
    let Ok(metadata) = fs::metadata(source) else {
        return;
    };
    let Ok(created) = metadata.created() else {
        return;
    };
    let Ok(seconds) = created.duration_since(std::time::UNIX_EPOCH) else {
        return;
    };
    let Ok(date) = Command::new("/bin/date")
        .args(["-r", &seconds.as_secs().to_string(), "+%m/%d/%Y %H:%M:%S"])
        .output()
    else {
        return;
    };
    if !date.status.success() {
        return;
    }
    let formatted = String::from_utf8_lossy(&date.stdout);
    let formatted = formatted.trim();
    if formatted.is_empty() {
        return;
    }
    let _ = Command::new("/usr/bin/SetFile")
        .args(["-d", formatted])
        .arg(output)
        .status();
}

pub fn clear_quarantine(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/xattr")
            .args(["-d", "com.apple.quarantine"])
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
    }
}

pub fn reveal_path(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| true)
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| true)
            .unwrap_or(false)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path.parent().unwrap_or(path))
            .spawn()
            .map(|_| true)
            .unwrap_or(false)
    }
}

pub fn open_path(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(target_os = "windows")]
    let command = "explorer";
    #[cfg(all(unix, not(target_os = "macos")))]
    let command = "xdg-open";

    Command::new(command)
        .arg(path)
        .spawn()
        .map(|_| true)
        .unwrap_or(false)
}

pub fn open_folder(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(target_os = "windows")]
    let command = "explorer";
    #[cfg(all(unix, not(target_os = "macos")))]
    let command = "xdg-open";

    Command::new(command)
        .arg(path)
        .spawn()
        .map(|_| true)
        .unwrap_or(false)
}

pub fn open_url(url: &str) -> bool {
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(target_os = "windows")]
    let command = "cmd";
    #[cfg(all(unix, not(target_os = "macos")))]
    let command = "xdg-open";

    #[cfg(target_os = "windows")]
    let mut cmd = Command::new(command);
    #[cfg(target_os = "windows")]
    cmd.args(["/C", "start", ""]);

    #[cfg(not(target_os = "windows"))]
    let mut cmd = Command::new(command);

    cmd.arg(url).spawn().map(|_| true).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::*;

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(1024 * 1024 * 150), "150 MB");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(5.4), "0:05");
        assert_eq!(format_duration(65.0), "1:05");
        assert_eq!(format_duration(3661.0), "1:01:01");
    }

    #[test]
    fn sanitizes_suffix() {
        assert_eq!(sanitize_suffix("_min"), "_min");
        assert_eq!(sanitize_suffix("../evil"), "..evil");
        assert_eq!(sanitize_suffix("a/b\\c:d"), "abcd");
    }

    #[test]
    fn derives_paths() {
        let mut settings = Settings::default();
        settings.images.output.suffix = "_min".into();
        let input = Path::new("/photos/trip/IMG_0001.jpeg");
        let rel = Path::new("trip/IMG_0001.jpeg");
        let out = derive_output_path(input, rel, MediaKind::Image, &settings);
        assert_eq!(out, PathBuf::from("/photos/trip/IMG_0001_min.jpg"));

        settings.images.output.custom_dir = Some(PathBuf::from("/exports"));
        let out = derive_output_path(input, rel, MediaKind::Image, &settings);
        assert_eq!(out, PathBuf::from("/exports/trip/IMG_0001_min.jpg"));

        settings.images.output.preserve_structure = false;
        let out = derive_output_path(input, rel, MediaKind::Image, &settings);
        assert_eq!(out, PathBuf::from("/exports/IMG_0001_min.jpg"));

        settings.images.output.prefix = "web_".into();
        settings.images.output.suffix = "-out".into();
        settings.images.output.subfolder = "converted".into();
        let out = derive_output_path(input, rel, MediaKind::Image, &settings);
        assert_eq!(
            out,
            PathBuf::from("/exports/converted/web_IMG_0001-out.jpg")
        );

        settings.images.output.custom_dir = None;
        let out = derive_output_path(input, rel, MediaKind::Image, &settings);
        assert_eq!(
            out,
            PathBuf::from("/photos/trip/converted/web_IMG_0001-out.jpg")
        );
    }

    #[test]
    fn sanitizes_output_subfolders() {
        assert_eq!(sanitize_subfolder_text("../evil/ok"), "evil/ok");
        assert_eq!(sanitize_subfolder_text("a\\b/./c"), "a/b/c");
        assert_eq!(sanitize_subfolder_text("  "), "");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn clears_quarantine_attribute() {
        let path = std::env::temp_dir().join(format!(
            "lela-quarantine-{}-{}.mp4",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::write(&path, b"test").unwrap();
        let status = Command::new("/usr/bin/xattr")
            .args(["-w", "com.apple.quarantine", "0081;00000000;Lela;"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        clear_quarantine(&path);
        let output = Command::new("/usr/bin/xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn compares_conversion_formats() {
        assert!(!same_output_format(Path::new("a.HEIC"), Path::new("a.jpg")));
        assert!(same_output_format(Path::new("a.jpeg"), Path::new("a.jpg")));
        assert!(same_output_format(Path::new("a.png"), Path::new("a.png")));
    }

    #[test]
    fn detects_existing_outputs() {
        let output = OutputSettings {
            prefix: "web_".into(),
            suffix: "_min".into(),
            subfolder: "converted".into(),
            ..Default::default()
        };
        assert!(looks_like_output(
            &output,
            Path::new("/x/photo_min.jpg"),
            Path::new("photo_min.jpg")
        ));
        assert!(looks_like_output(
            &output,
            Path::new("/x/web_photo.jpg"),
            Path::new("web_photo.jpg")
        ));
        assert!(looks_like_output(
            &output,
            Path::new("/x/converted/photo.jpg"),
            Path::new("converted/photo.jpg")
        ));
        assert!(!looks_like_output(
            &output,
            Path::new("/x/photo.jpg"),
            Path::new("photo.jpg")
        ));
    }

    #[test]
    fn does_not_duplicate_output_affixes() {
        let mut settings = Settings::default();
        settings.images.output.prefix = "web_".into();
        settings.images.output.suffix = "_min".into();
        let out = derive_output_path(
            Path::new("/photos/web_photo_min.jpg"),
            Path::new("web_photo_min.jpg"),
            MediaKind::Image,
            &settings,
        );
        assert_eq!(out, PathBuf::from("/photos/web_photo_min.jpg"));
    }

    #[test]
    fn reuses_original_output_name_after_deletion() {
        let dir = std::env::temp_dir().join(format!(
            "lela-reuse-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("photo.heic");
        let output = dir.join("photo_min.jpg");
        fs::write(&source, b"source").unwrap();
        fs::write(&output, b"output").unwrap();
        let final_path = finalize_deleted_original(&source, &output, true).expect("reuse name");
        assert_eq!(final_path, dir.join("photo.jpg"));
        assert!(!source.exists());
        assert!(dir.join("photo.jpg").exists());

        let source = dir.join("same.jpg");
        let output = dir.join("same_min.jpg");
        fs::write(&source, b"source").unwrap();
        fs::write(&output, b"output").unwrap();
        let final_path =
            finalize_deleted_original(&source, &output, true).expect("replace same name");
        assert_eq!(final_path, source);
        assert_eq!(fs::read(&source).unwrap(), b"output");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn makes_temp_names() {
        assert_eq!(
            temp_path(Path::new("/tmp/clip.mp4")),
            PathBuf::from("/tmp/clip.lela-part.mp4")
        );
    }
}
