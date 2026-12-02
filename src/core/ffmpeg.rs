use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct Ffmpeg {
    pub ffmpeg: PathBuf,
    pub ffprobe: Option<PathBuf>,
    pub version: String,
    pub encoders: HashSet<String>,
    pub origin: String,
}

impl Ffmpeg {
    /// Looks for ffmpeg in the override directory, next to the app bundle,
    /// in the dev vendor folder, and finally on PATH.
    pub fn detect(user_dir: Option<&Path>) -> Option<Self> {
        let mut candidates: Vec<(PathBuf, String)> = Vec::new();

        if let Some(dir) = env::var_os("LELA_FFMPEG_DIR") {
            candidates.push((PathBuf::from(dir), "environment".to_string()));
        }
        if let Some(dir) = user_dir {
            candidates.push((dir.to_path_buf(), "custom path".to_string()));
        }
        if let Ok(exe) = env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push((dir.join("../Resources/bin"), "bundled".to_string()));
            candidates.push((dir.join("ffmpeg-bin"), "bundled".to_string()));
            candidates.push((dir.to_path_buf(), "bundled".to_string()));
        }
        candidates.push((
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("vendor/ffmpeg/bin"),
            "project vendor".to_string(),
        ));

        if let Some(path) = env::var_os("PATH") {
            for dir in env::split_paths(&path) {
                candidates.push((dir, "system PATH".to_string()));
            }
        }

        let mut seen = HashSet::new();
        for (dir, origin) in candidates {
            let key = dir.to_string_lossy().to_string();
            if !seen.insert(key) {
                continue;
            }
            if let Some(found) = Self::inspect(&dir, &origin) {
                return Some(found);
            }
        }
        None
    }

    fn inspect(dir: &Path, origin: &str) -> Option<Self> {
        let binary = if dir.is_file() {
            dir.to_path_buf()
        } else {
            dir.join(executable_name("ffmpeg"))
        };
        if !binary.is_file() {
            return None;
        }

        let output = Command::new(&binary)
            .arg("-version")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }

        let version_text = String::from_utf8_lossy(&output.stdout);
        let version = parse_version(&version_text);

        let encoders = Command::new(&binary)
            .args(["-hide_banner", "-encoders"])
            .stdin(Stdio::null())
            .output()
            .ok()
            .map(|out| parse_encoders(&String::from_utf8_lossy(&out.stdout)))
            .unwrap_or_default();

        let ffprobe = binary
            .parent()
            .map(|parent| parent.join(executable_name("ffprobe")))
            .filter(|path| path.is_file());

        Some(Self {
            ffmpeg: binary,
            ffprobe,
            version,
            encoders,
            origin: origin.to_string(),
        })
    }

    pub fn has(&self, encoder: &str) -> bool {
        self.encoders.contains(encoder)
    }

    pub fn first_available(&self, candidates: &[&str]) -> Option<String> {
        candidates
            .iter()
            .find(|name| self.encoders.contains(**name))
            .map(|name| (*name).to_string())
    }

    pub fn summary(&self) -> String {
        format!("ffmpeg {} · {}", self.version, self.origin)
    }
}

fn executable_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

fn parse_version(text: &str) -> String {
    let raw = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(2))
        .unwrap_or("unknown");
    raw.split('-').next().unwrap_or(raw).to_string()
}

fn parse_encoders(text: &str) -> HashSet<String> {
    let mut encoders = HashSet::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(flags) = parts.next() else {
            continue;
        };
        if flags.len() != 6 {
            continue;
        }
        let Some(first) = flags.chars().next() else {
            continue;
        };
        if !matches!(first, 'V' | 'A' | 'S') {
            continue;
        }
        if !flags
            .chars()
            .all(|c| matches!(c, 'V' | 'A' | 'S' | 'F' | 'D' | 'X' | '.'))
        {
            continue;
        }
        let Some(name) = parts.next() else {
            continue;
        };
        if !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        encoders.insert(name.to_string());
    }
    encoders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_line() {
        assert_eq!(
            parse_version("ffmpeg version 7.1.1 Copyright (c) 2000-2025\nbuilt with clang"),
            "7.1.1"
        );
    }

    #[test]
    fn strips_build_urls_from_versions() {
        assert_eq!(
            parse_version("ffmpeg version 9.1-https://www.martin-riedl.de Copyright (c) 2000-2026"),
            "9.1"
        );
    }

    #[test]
    fn parses_encoder_table() {
        let text = "\
Encoders:
 V..... = Video
 ------
 V....D libx264              libx264 H.264 / AVC
 VFS..D png                  PNG image
 A....D aac                  AAC (Advanced Audio Coding)
";
        let encoders = parse_encoders(text);
        assert!(encoders.contains("libx264"));
        assert!(encoders.contains("png"));
        assert!(encoders.contains("aac"));
        assert!(!encoders.contains("="));
        assert!(!encoders.contains("V....D"));
    }

    #[test]
    fn finds_installed_ffmpeg_when_present() {
        if let Some(ffmpeg) = Ffmpeg::detect(None) {
            assert!(ffmpeg.ffmpeg.is_file());
            assert!(!ffmpeg.encoders.is_empty());
        }
    }
}
