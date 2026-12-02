use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, CornerRadius, RichText, Sense, Stroke, Vec2};

use crate::core::ffmpeg::Ffmpeg;
use crate::core::util;
use crate::ui::{icons, theme, widgets};

const PREVIEW_FPS: f32 = 8.0;
const PREVIEW_SECONDS: f32 = 6.0;
const PREVIEW_WIDTH: u32 = 480;
const PREVIEW_HEIGHT: u32 = 270;
const MAX_FRAMES: usize = 80;

enum PreviewState {
    Idle,
    Loading,
    Ready,
    Failed(String),
}

enum PreviewMessage {
    Ready(Vec<egui::ColorImage>),
    Failed(String),
}

pub struct VideoPreview {
    key: Option<u64>,
    frames: Vec<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
    current: usize,
    playing: bool,
    play_started: Option<Instant>,
    looping: bool,
    speed: f32,
    start_s: f64,
    window_s: f64,
    state: PreviewState,
    rx: Option<Receiver<PreviewMessage>>,
    cancel: Option<Arc<AtomicBool>>,
    child: Option<Arc<Mutex<Option<Child>>>>,
}

impl Default for VideoPreview {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoPreview {
    pub fn new() -> Self {
        Self {
            key: None,
            frames: Vec::new(),
            texture: None,
            current: 0,
            playing: false,
            play_started: None,
            looping: true,
            speed: 1.0,
            start_s: 0.0,
            window_s: PREVIEW_SECONDS as f64,
            state: PreviewState::Idle,
            rx: None,
            cancel: None,
            child: None,
        }
    }

    pub fn ensure(
        &mut self,
        id: u64,
        path: &Path,
        start_s: f64,
        window_s: f64,
        ffmpeg: Option<Arc<Ffmpeg>>,
    ) {
        let start_s = start_s.max(0.0);
        let window_s = window_s.clamp(0.1, PREVIEW_SECONDS as f64);
        let start_key = (start_s * 1000.0).round() as i64;
        let window_key = (window_s * 1000.0).round() as i64;
        if self.key == Some(id)
            && self.start_s.to_bits() == start_s.to_bits()
            && self.window_s.to_bits() == window_s.to_bits()
        {
            return;
        }
        let _ = (start_key, window_key);
        self.stop();
        self.key = Some(id);
        self.start_s = start_s;
        self.window_s = window_s;
        self.frames.clear();
        self.texture = None;
        self.current = 0;
        self.playing = false;
        self.play_started = None;
        self.state = PreviewState::Loading;

        let Some(ffmpeg) = ffmpeg else {
            self.state = PreviewState::Failed("ffmpeg was not found".to_string());
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let child_slot = Arc::new(Mutex::new(None));
        let worker_cancel = cancel.clone();
        let worker_slot = child_slot.clone();
        let path = path.to_path_buf();

        thread::spawn(move || {
            let result = extract_frames(
                &ffmpeg,
                &path,
                start_s,
                window_s,
                &worker_cancel,
                &worker_slot,
            );
            if worker_cancel.load(Ordering::SeqCst) {
                return;
            }
            match result {
                Ok(frames) if !frames.is_empty() => {
                    let _ = tx.send(PreviewMessage::Ready(frames));
                }
                Ok(_) => {
                    let _ = tx.send(PreviewMessage::Failed(
                        "No preview frames were produced".to_string(),
                    ));
                }
                Err(error) => {
                    let _ = tx.send(PreviewMessage::Failed(error));
                }
            }
        });

        self.rx = Some(rx);
        self.cancel = Some(cancel);
        self.child = Some(child_slot);
    }

    pub fn clear(&mut self) {
        if self.key.is_none() && matches!(self.state, PreviewState::Idle) {
            return;
        }
        self.stop();
        self.key = None;
        self.frames.clear();
        self.texture = None;
        self.current = 0;
        self.playing = false;
        self.play_started = None;
        self.state = PreviewState::Idle;
    }

    fn stop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(slot) = &self.child
            && let Ok(mut slot) = slot.lock()
            && let Some(mut child) = slot.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.cancel = None;
        self.child = None;
        self.rx = None;
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else {
            return;
        };
        match rx.try_recv() {
            Ok(PreviewMessage::Ready(frames)) => {
                self.frames = frames;
                self.current = 0;
                self.texture = None;
                self.state = PreviewState::Ready;
                self.upload(ctx);
            }
            Ok(PreviewMessage::Failed(error)) => {
                self.state = PreviewState::Failed(error);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                if matches!(self.state, PreviewState::Loading) {
                    self.state = PreviewState::Failed("Preview worker stopped".to_string());
                }
                self.rx = None;
            }
        }
    }

    pub fn is_busy(&self) -> bool {
        self.playing || matches!(self.state, PreviewState::Loading)
    }

    fn upload(&mut self, ctx: &egui::Context) {
        if self.frames.is_empty() {
            return;
        }
        let image = self.frames[self.current].clone();
        if let Some(texture) = &mut self.texture {
            texture.set(image, egui::TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture(
                format!("lela-video-preview-{}", self.key.unwrap_or_default()),
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, path: &Path, poster: Option<&egui::TextureHandle>) {
        let palette = theme::Palette::get(ui.ctx());
        let width = ui.available_width().min(520.0);
        let height = (width * 0.5).clamp(100.0, 260.0);
        let (preview_rect, preview_response) =
            ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

        if self.playing
            && !self.frames.is_empty()
            && let Some(started) = self.play_started
        {
            let elapsed = started.elapsed().as_secs_f32() * self.speed;
            let position = elapsed * PREVIEW_FPS;
            let last = self.frames.len().saturating_sub(1);
            let frame = if self.looping {
                (position as usize) % self.frames.len()
            } else {
                (position as usize).min(last)
            };
            if frame != self.current {
                self.current = frame;
                self.upload(ui.ctx());
            }
            if !self.looping && position as usize >= last {
                self.playing = false;
                self.play_started = None;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }

        ui.painter()
            .rect_filled(preview_rect, CornerRadius::same(8), palette.surface_alt);

        match &self.state {
            PreviewState::Ready => {
                if let Some(texture) = &self.texture {
                    ui.put(
                        preview_rect,
                        egui::Image::new(texture)
                            .max_size(preview_rect.size())
                            .corner_radius(8.0),
                    );
                }
            }
            PreviewState::Loading => {
                if let Some(poster) = poster {
                    ui.put(
                        preview_rect,
                        egui::Image::new(poster)
                            .max_size(preview_rect.size())
                            .corner_radius(8.0),
                    );
                    ui.put(
                        egui::Rect::from_min_size(
                            egui::pos2(preview_rect.left() + 8.0, preview_rect.bottom() - 30.0),
                            Vec2::splat(18.0),
                        ),
                        egui::Spinner::new().size(16.0),
                    );
                } else {
                    ui.put(
                        egui::Rect::from_center_size(preview_rect.center(), Vec2::splat(24.0)),
                        egui::Spinner::new(),
                    );
                    ui.painter().text(
                        egui::pos2(preview_rect.center().x, preview_rect.center().y + 24.0),
                        egui::Align2::CENTER_CENTER,
                        "Preparing preview",
                        egui::FontId::proportional(10.0),
                        palette.text_muted,
                    );
                }
            }
            PreviewState::Failed(error) => {
                let galley = ui.painter().layout_no_wrap(
                    icons::ALERT.to_string(),
                    egui::FontId::new(20.0, icons::family()),
                    palette.text_faint,
                );
                ui.painter().galley(
                    egui::pos2(
                        preview_rect.center().x - galley.size().x / 2.0,
                        preview_rect.center().y - galley.size().y / 2.0 - 10.0,
                    ),
                    galley,
                    palette.text_faint,
                );
                ui.painter().text(
                    egui::pos2(preview_rect.center().x, preview_rect.center().y + 18.0),
                    egui::Align2::CENTER_CENTER,
                    "Preview unavailable",
                    egui::FontId::proportional(10.0),
                    palette.text_muted,
                );
                preview_response.clone().on_hover_text(error);
            }
            PreviewState::Idle => {}
        }

        ui.add_space(2.0);
        let has_frames = !self.frames.is_empty();
        ui.horizontal(|ui| {
            let (glyph, tip) = if self.playing {
                (icons::PAUSE, "Pause preview")
            } else {
                (icons::PLAY, "Play silent preview")
            };
            if widgets::icon_button_tinted(ui, glyph, tip, None, has_frames, 26.0).clicked() {
                if self.playing {
                    self.playing = false;
                    self.play_started = None;
                } else {
                    self.playing = true;
                    let offset = self.current as f32 / (PREVIEW_FPS * self.speed);
                    self.play_started = Some(Instant::now() - Duration::from_secs_f32(offset));
                }
            }
            if widgets::icon_button_enabled(
                ui,
                icons::STEP_BACKWARD,
                "Step back one frame",
                has_frames,
            )
            .clicked()
                && self.current > 0
            {
                self.current -= 1;
                self.playing = false;
                self.play_started = None;
                self.upload(ui.ctx());
            }
            if widgets::icon_button_enabled(
                ui,
                icons::STEP_FORWARD,
                "Step forward one frame",
                has_frames,
            )
            .clicked()
                && self.current + 1 < self.frames.len()
            {
                self.current += 1;
                self.playing = false;
                self.play_started = None;
                self.upload(ui.ctx());
            }

            let timeline_width = (ui.available_width() - 60.0).max(40.0);
            let (track, response) =
                ui.allocate_exact_size(Vec2::new(timeline_width, 20.0), Sense::click_and_drag());
            let fraction = if self.frames.len() > 1 {
                self.current as f32 / (self.frames.len() - 1) as f32
            } else {
                0.0
            };
            let bar = egui::Rect::from_center_size(track.center(), Vec2::new(track.width(), 4.0));
            let painter = ui.painter();
            painter.rect_filled(bar, CornerRadius::same(2), palette.border_strong);
            if has_frames {
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        bar.min,
                        Vec2::new(bar.width() * fraction, bar.height()),
                    ),
                    CornerRadius::same(2),
                    palette.accent,
                );
                painter.circle_filled(
                    egui::pos2(bar.left() + bar.width() * fraction, bar.center().y),
                    5.0,
                    palette.surface,
                );
                painter.circle_stroke(
                    egui::pos2(bar.left() + bar.width() * fraction, bar.center().y),
                    5.0,
                    Stroke::new(1.0, palette.border_strong),
                );
                if let Some(pointer) = response.interact_pointer_pos()
                    && (response.clicked() || response.dragged())
                {
                    let fraction = ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
                    self.current =
                        (fraction * (self.frames.len().saturating_sub(1)) as f32).round() as usize;
                    self.playing = false;
                    self.play_started = None;
                    self.upload(ui.ctx());
                }
                response.clone().on_hover_text("Scrub preview");
            }

            let time = if has_frames {
                format!(
                    "{:.1}/{:.1}s",
                    self.start_s as f32 + self.current as f32 / PREVIEW_FPS,
                    self.start_s as f32 + self.frames.len() as f32 / PREVIEW_FPS
                )
            } else {
                "0.0s".to_string()
            };
            ui.label(
                RichText::new(time)
                    .family(egui::FontFamily::Monospace)
                    .size(8.5)
                    .color(palette.text_faint),
            );
        });

        ui.add_space(1.0);
        ui.horizontal(|ui| {
            let speeds = [(0.5, "0.5×"), (1.0, "1×"), (1.5, "1.5×"), (2.0, "2×")];
            egui::ComboBox::from_id_salt("preview_speed")
                .width(52.0)
                .selected_text(
                    speeds
                        .iter()
                        .find(|(speed, _)| (*speed - self.speed).abs() < 0.01)
                        .map(|(_, label)| *label)
                        .unwrap_or("1×"),
                )
                .show_ui(ui, |ui| {
                    for (speed, label) in speeds {
                        if ui
                            .selectable_label((self.speed - speed).abs() < 0.01, label)
                            .clicked()
                        {
                            self.speed = speed;
                            if self.playing {
                                let offset = self.current as f32 / (PREVIEW_FPS * self.speed);
                                self.play_started =
                                    Some(Instant::now() - Duration::from_secs_f32(offset));
                            }
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text("Playback speed");

            let loop_icon = if self.looping {
                icons::REPEAT
            } else {
                icons::REPEAT_OFF
            };
            let loop_tip = if self.looping {
                "Loop preview on"
            } else {
                "Loop preview off"
            };
            if widgets::icon_button_tinted(
                ui,
                loop_icon,
                loop_tip,
                Some(if self.looping {
                    palette.accent
                } else {
                    palette.text_muted
                }),
                true,
                24.0,
            )
            .clicked()
            {
                self.looping = !self.looping;
            }

            widgets::aligned_right(ui, |ui| {
                if widgets::icon_button_sized(
                    ui,
                    icons::OPEN_IN_NEW,
                    "Open in player with audio",
                    24.0,
                )
                .clicked()
                {
                    util::open_path(path);
                }
            });
        });
    }
}

impl Drop for VideoPreview {
    fn drop(&mut self) {
        self.stop();
    }
}

fn extract_frames(
    ffmpeg: &Ffmpeg,
    path: &Path,
    start_s: f64,
    window_s: f64,
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
) -> Result<Vec<egui::ColorImage>, String> {
    let filter = format!(
        "fps={PREVIEW_FPS},scale={PREVIEW_WIDTH}:{PREVIEW_HEIGHT}:force_original_aspect_ratio=decrease"
    );
    let mut command = Command::new(&ffmpeg.ffmpeg);
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-ss"])
        .arg(format!("{start_s:.3}"))
        .arg("-i")
        .arg(path)
        .args([
            "-t",
            &format!("{window_s:.3}"),
            "-vf",
            &filter,
            "-f",
            "image2pipe",
            "-c:v",
            "mjpeg",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start preview decode: {error}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Preview decoder has no output".to_string())?;
    if let Ok(mut slot) = child_slot.lock() {
        *slot = Some(child);
    }
    if cancel.load(Ordering::SeqCst) {
        if let Ok(mut slot) = child_slot.lock()
            && let Some(mut child) = slot.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        return Err("Preview cancelled".to_string());
    }

    let mut data = Vec::new();
    stdout
        .read_to_end(&mut data)
        .map_err(|error| format!("Could not read preview frames: {error}"))?;

    if let Ok(mut slot) = child_slot.lock()
        && let Some(mut child) = slot.take()
    {
        let _ = child.wait();
    }
    if cancel.load(Ordering::SeqCst) {
        return Err("Preview cancelled".to_string());
    }

    let frames = decode_jpeg_frames(&data);
    if frames.is_empty() {
        Err("This video could not be decoded for preview".to_string())
    } else {
        Ok(frames)
    }
}

fn decode_jpeg_frames(data: &[u8]) -> Vec<egui::ColorImage> {
    let mut frames = Vec::new();
    let mut index = 0;
    while index + 1 < data.len() && frames.len() < MAX_FRAMES {
        if data[index] == 0xFF && data[index + 1] == 0xD8 {
            if let Some(end_offset) = find_marker(&data[index + 2..], 0xFF, 0xD9) {
                let end = index + 2 + end_offset + 2;
                if let Ok(image) = image::load_from_memory(&data[index..end]) {
                    let rgba = image.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    if width > 0 && height > 0 {
                        frames.push(egui::ColorImage::from_rgba_unmultiplied(
                            [width as usize, height as usize],
                            rgba.as_raw(),
                        ));
                    }
                }
                index = end;
                continue;
            }
            break;
        }
        index += 1;
    }
    frames
}

fn find_marker(data: &[u8], first: u8, second: u8) -> Option<usize> {
    data.windows(2)
        .position(|pair| pair[0] == first && pair[1] == second)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_loads_frames() {
        let Some(ffmpeg) = Ffmpeg::detect(None) else {
            eprintln!("skipping preview manager test: ffmpeg not found");
            return;
        };
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "lela-preview-manager-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("clip.mp4");
        let status = Command::new(&ffmpeg.ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=24",
                "-t",
                "1",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video)
            .status()
            .expect("generate preview fixture");
        assert!(status.success());

        let ctx = egui::Context::default();
        let mut preview = VideoPreview::new();
        preview.ensure(
            1,
            &video,
            0.0,
            PREVIEW_SECONDS as f64,
            Some(Arc::new(ffmpeg)),
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        while preview.frames.is_empty() && Instant::now() < deadline {
            preview.poll(&ctx);
            thread::sleep(Duration::from_millis(40));
        }
        assert!(
            !preview.frames.is_empty(),
            "preview manager produced no frames"
        );
        preview.clear();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decodes_preview_frames() {
        let Some(ffmpeg) = Ffmpeg::detect(None) else {
            eprintln!("skipping preview test: ffmpeg not found");
            return;
        };
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("lela-preview-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("clip.mp4");
        let status = Command::new(&ffmpeg.ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=24",
                "-t",
                "1",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video)
            .status()
            .expect("generate preview fixture");
        assert!(status.success());

        let cancel = AtomicBool::new(false);
        let slot = Mutex::new(None);
        let frames =
            extract_frames(&ffmpeg, &video, 0.0, PREVIEW_SECONDS as f64, &cancel, &slot).unwrap();
        assert!(!frames.is_empty());
        assert!(frames[0].size[0] <= 480 && frames[0].size[1] <= 270);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
