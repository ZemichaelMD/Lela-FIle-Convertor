use std::collections::{HashMap, HashSet, VecDeque, hash_map::DefaultHasher};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::UNIX_EPOCH;

use crossbeam_channel::{Receiver, unbounded};
use egui::{Color32, ColorImage, TextureHandle, TextureOptions};

use crate::core::ffmpeg::Ffmpeg;
use crate::core::model::{MediaKind, MediaMeta};
use crate::core::probe;

struct Request {
    id: u64,
    path: PathBuf,
    kind: MediaKind,
    ffmpeg: Option<Arc<Ffmpeg>>,
}

struct Response {
    id: u64,
    image: Option<ColorImage>,
    meta: Option<MediaMeta>,
}

#[derive(Default)]
struct RequestQueue {
    pending: VecDeque<Request>,
}

pub struct ThumbnailManager {
    queue: Arc<(Mutex<RequestQueue>, Condvar)>,
    rx: Receiver<Response>,
    textures: HashMap<u64, TextureHandle>,
    images: HashMap<u64, ColorImage>,
    rotated: HashMap<(u64, u16), TextureHandle>,
    requested: HashSet<u64>,
    failed: HashSet<u64>,
    busy: usize,
}

impl ThumbnailManager {
    pub fn new() -> Self {
        let (response_tx, rx) = unbounded::<Response>();
        let queue = Arc::new((Mutex::new(RequestQueue::default()), Condvar::new()));

        for _ in 0..4 {
            let shared_queue = queue.clone();
            let responses = response_tx.clone();
            thread::spawn(move || {
                let (lock, cvar) = shared_queue.as_ref();
                loop {
                    let request = {
                        let mut pending = lock.lock().unwrap();
                        while pending.pending.is_empty() {
                            pending = cvar.wait(pending).unwrap();
                        }
                        pending.pending.pop_front()
                    };
                    let Some(request) = request else {
                        break;
                    };
                    let image =
                        render_thumbnail(&request.path, request.kind, request.ffmpeg.as_deref());
                    let meta = match (&request.ffmpeg, request.kind) {
                        (Some(ffmpeg), MediaKind::Video) => {
                            Some(probe::probe(ffmpeg, &request.path, MediaKind::Video))
                        }
                        (Some(ffmpeg), MediaKind::Image)
                            if matches!(
                                crate::core::util::extension_of(&request.path).as_str(),
                                "heic" | "heif"
                            ) =>
                        {
                            Some(probe::probe(ffmpeg, &request.path, MediaKind::Image))
                        }
                        _ => None,
                    };
                    if responses
                        .send(Response {
                            id: request.id,
                            image,
                            meta,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(response_tx);

        Self {
            queue,
            rx,
            textures: HashMap::new(),
            images: HashMap::new(),
            rotated: HashMap::new(),
            requested: HashSet::new(),
            failed: HashSet::new(),
            busy: 0,
        }
    }

    pub fn request(&mut self, id: u64, path: &Path, kind: MediaKind, ffmpeg: Option<Arc<Ffmpeg>>) {
        self.enqueue(id, path, kind, ffmpeg, true);
    }

    pub fn request_background(
        &mut self,
        id: u64,
        path: &Path,
        kind: MediaKind,
        ffmpeg: Option<Arc<Ffmpeg>>,
    ) {
        self.enqueue(id, path, kind, ffmpeg, false);
    }

    fn enqueue(
        &mut self,
        id: u64,
        path: &Path,
        kind: MediaKind,
        ffmpeg: Option<Arc<Ffmpeg>>,
        priority: bool,
    ) {
        if self.textures.contains_key(&id) || self.failed.contains(&id) {
            return;
        }
        if self.requested.contains(&id) {
            if priority {
                let (lock, cvar) = self.queue.as_ref();
                if let Ok(mut pending) = lock.lock()
                    && let Some(position) =
                        pending.pending.iter().position(|request| request.id == id)
                    && let Some(request) = pending.pending.remove(position)
                {
                    pending.pending.push_front(request);
                    cvar.notify_one();
                }
            }
            return;
        }
        self.requested.insert(id);
        self.busy += 1;
        let (lock, cvar) = self.queue.as_ref();
        if let Ok(mut pending) = lock.lock() {
            let request = Request {
                id,
                path: path.to_path_buf(),
                kind,
                ffmpeg,
            };
            if priority {
                pending.pending.push_front(request);
            } else {
                pending.pending.push_back(request);
            }
            cvar.notify_one();
        } else {
            self.busy = self.busy.saturating_sub(1);
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<(u64, MediaMeta)> {
        let mut metas = Vec::new();
        let mut processed = 0;
        while processed < 4 {
            let response = match self.rx.try_recv() {
                Ok(response) => response,
                Err(crossbeam_channel::TryRecvError::Empty) => break,
                Err(crossbeam_channel::TryRecvError::Disconnected) => break,
            };
            processed += 1;
            self.busy = self.busy.saturating_sub(1);
            if let Some(meta) = response.meta {
                metas.push((response.id, meta));
            }
            match response.image {
                Some(image) => {
                    self.rotated.retain(|(id, _), _| *id != response.id);
                    self.images.insert(response.id, image.clone());
                    let texture = ctx.load_texture(
                        format!("lela-thumb-{}", response.id),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.textures.insert(response.id, texture);
                }
                None => {
                    self.failed.insert(response.id);
                }
            }
        }
        metas
    }

    pub fn texture(&self, id: u64) -> Option<&TextureHandle> {
        self.textures.get(&id)
    }

    pub fn rotated_texture(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        rotation_deg: u16,
    ) -> Option<TextureHandle> {
        let rotation = (rotation_deg / 90 * 90) % 360;
        if rotation == 0 {
            return self.textures.get(&id).cloned();
        }
        let key = (id, rotation);
        if let Some(texture) = self.rotated.get(&key) {
            return Some(texture.clone());
        }
        let image = self.images.get(&id)?;
        let rotated = rotate_color_image(image, rotation);
        let texture = ctx.load_texture(
            format!("lela-thumb-{id}-rot{rotation}"),
            rotated,
            TextureOptions::LINEAR,
        );
        self.rotated.insert(key, texture.clone());
        Some(texture)
    }

    pub fn is_busy(&self) -> bool {
        self.busy > 0
    }

    pub fn clear(&mut self) {
        self.textures.clear();
        self.images.clear();
        self.rotated.clear();
        self.requested.clear();
        self.failed.clear();
    }
}

impl Default for ThumbnailManager {
    fn default() -> Self {
        Self::new()
    }
}

fn render_thumbnail(path: &Path, kind: MediaKind, ffmpeg: Option<&Ffmpeg>) -> Option<ColorImage> {
    if let Some(cached) = cached_thumbnail(path) {
        return Some(cached);
    }

    let image = if kind == MediaKind::Image
        && let Ok(image) = image::open(path)
    {
        to_color_image(&image)
    } else {
        let ffmpeg = ffmpeg?;
        let bytes = ffmpeg_frame(ffmpeg, path, kind)?;
        let image = image::load_from_memory(&bytes).ok()?;
        to_color_image(&image)
    };
    if let Some(image) = &image {
        cache_thumbnail(path, image);
    }
    image
}

fn cache_path(path: &Path) -> Option<PathBuf> {
    let metadata = fs::metadata(path).ok()?;
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    if let Ok(modified) = metadata.modified()
        && let Ok(duration) = modified.duration_since(UNIX_EPOCH)
    {
        duration.as_nanos().hash(&mut hasher);
    }
    let root = dirs::cache_dir()?.join("LelaFileConvertor/thumbnails");
    Some(root.join(format!("{:016x}.png", hasher.finish())))
}

fn cached_thumbnail(path: &Path) -> Option<ColorImage> {
    let cache = cache_path(path)?;
    let image = image::open(cache).ok()?;
    to_color_image(&image)
}

fn cache_thumbnail(path: &Path, image: &ColorImage) {
    let Some(cache) = cache_path(path) else {
        return;
    };
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let [width, height] = image.size;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in &image.pixels {
        rgba.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
    }
    if let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, rgba) {
        let _ = buffer.save(cache);
    }
}

fn ffmpeg_frame(ffmpeg: &Ffmpeg, path: &Path, kind: MediaKind) -> Option<Vec<u8>> {
    let attempt = |seek: bool| -> Option<Vec<u8>> {
        let mut command = std::process::Command::new(&ffmpeg.ffmpeg);
        command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
        if seek {
            command.args(["-ss", "1"]);
        }
        command
            .args(["-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=240:-2:flags=lanczos",
                "-f",
                "image2pipe",
                "-c:v",
                "mjpeg",
                "-",
            ])
            .stdin(Stdio::null());
        let output = command.output().ok()?;
        if output.status.success() && !output.stdout.is_empty() {
            Some(output.stdout)
        } else {
            None
        }
    };

    if kind == MediaKind::Video {
        attempt(true).or_else(|| attempt(false))
    } else {
        attempt(false)
    }
}

fn to_color_image(image: &image::DynamicImage) -> Option<ColorImage> {
    let thumbnail = image.thumbnail(240, 150);
    let rgba = thumbnail.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba.as_raw(),
    ))
}

fn rotate_color_image(image: &ColorImage, rotation_deg: u16) -> ColorImage {
    let [width, height] = image.size;
    if rotation_deg.is_multiple_of(360) {
        return image.clone();
    }
    let (new_width, new_height) = if rotation_deg % 180 == 90 {
        (height, width)
    } else {
        (width, height)
    };
    let mut pixels = vec![Color32::TRANSPARENT; new_width * new_height];
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = match rotation_deg % 360 {
                90 => (height - 1 - y, x),
                180 => (width - 1 - x, height - 1 - y),
                270 => (y, width - 1 - x),
                _ => (x, y),
            };
            pixels[dy * new_width + dx] = image.pixels[y * width + x];
        }
    }
    ColorImage::new([new_width, new_height], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_preview_images() {
        let image = ColorImage::new([2, 1], vec![Color32::RED, Color32::BLUE]);
        let rotated = rotate_color_image(&image, 90);
        assert_eq!(rotated.size, [1, 2]);
        assert_eq!(rotated.pixels, vec![Color32::RED, Color32::BLUE]);
        let back = rotate_color_image(&rotated, 270);
        assert_eq!(back.size, [2, 1]);
        assert_eq!(back.pixels, vec![Color32::RED, Color32::BLUE]);
    }

    #[test]
    fn renders_an_image_thumbnail() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path =
            std::env::temp_dir().join(format!("lela-thumb-{}-{nanos}.png", std::process::id()));
        let image = image::RgbaImage::from_pixel(64, 40, image::Rgba([200, 150, 80, 255]));
        image.save(&path).unwrap();

        let thumbnail = render_thumbnail(&path, MediaKind::Image, None);
        assert!(thumbnail.is_some(), "expected an image thumbnail");
        let thumbnail = thumbnail.unwrap();
        assert!(thumbnail.size[0] > 0 && thumbnail.size[1] > 0);

        let _ = std::fs::remove_file(&path);
    }
}
