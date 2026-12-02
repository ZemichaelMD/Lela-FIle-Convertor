use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::core::command::{self, EncodePlan};
use crate::core::ffmpeg::Ffmpeg;
use crate::core::model::{Exists, ImageSettings, MediaKind, VideoSettings};
use crate::core::probe;
use crate::core::util;

#[derive(Debug, Clone)]
pub enum EncodeSpec {
    Image(ImageSettings),
    Video(VideoSettings),
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: u64,
    pub input: PathBuf,
    pub temp_out: PathBuf,
    pub final_out: PathBuf,
    pub kind: MediaKind,
    pub edits: crate::core::model::MediaEdits,
    pub spec: EncodeSpec,
    pub passlog_dir: PathBuf,
    pub on_exists: Exists,
    pub keep_only_if_smaller: bool,
    pub preserve_timestamps: bool,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Started {
        id: u64,
        pass_count: u8,
    },
    Progress {
        id: u64,
        fraction: f32,
        speed: Option<f32>,
        pass: u8,
    },
    Finished {
        id: u64,
        out_path: PathBuf,
        out_size: u64,
        elapsed_ms: u128,
    },
    Skipped {
        id: u64,
        reason: String,
    },
    Failed {
        id: u64,
        error: String,
    },
    BatchDone {
        elapsed_ms: u128,
    },
}

type ChildSlot = Arc<Mutex<Option<Child>>>;
type ChildMap = Arc<Mutex<HashMap<u64, ChildSlot>>>;

#[derive(Clone)]
struct Shared {
    ffmpeg: Arc<Ffmpeg>,
    cancel: Arc<AtomicBool>,
    children: ChildMap,
    tx: Sender<EngineEvent>,
    pending: Arc<AtomicUsize>,
    started: Instant,
}

pub struct Engine {
    cancel: Arc<AtomicBool>,
    children: ChildMap,
    handles: Vec<JoinHandle<()>>,
    events: Receiver<EngineEvent>,
    pub started: Instant,
}

impl Engine {
    pub fn start(
        ffmpeg: Arc<Ffmpeg>,
        jobs: Vec<Job>,
        image_workers: usize,
        video_workers: usize,
    ) -> Self {
        let (tx, events) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let children = Arc::new(Mutex::new(HashMap::new()));
        let pending = Arc::new(AtomicUsize::new(jobs.len()));
        let started = Instant::now();

        let (image_tx, image_rx) = unbounded::<Job>();
        let (video_tx, video_rx) = unbounded::<Job>();
        for job in jobs {
            let _ = match job.kind {
                MediaKind::Image => image_tx.send(job),
                MediaKind::Video => video_tx.send(job),
            };
        }
        drop(image_tx);
        drop(video_tx);

        let shared = Shared {
            ffmpeg,
            cancel: cancel.clone(),
            children: children.clone(),
            tx,
            pending,
            started,
        };

        let mut handles = Vec::new();
        for _ in 0..image_workers.max(1) {
            let shared = shared.clone();
            let rx = image_rx.clone();
            handles.push(thread::spawn(move || worker_loop(shared, rx)));
        }
        for _ in 0..video_workers.max(1) {
            let shared = shared.clone();
            let rx = video_rx.clone();
            handles.push(thread::spawn(move || worker_loop(shared, rx)));
        }

        Self {
            cancel,
            children,
            handles,
            events,
            started,
        }
    }

    pub fn poll(&self) -> Vec<EngineEvent> {
        self.events.try_iter().collect()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        kill_children(&self.children);
    }

    pub fn shutdown(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        kill_children(&self.children);
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn kill_children(children: &ChildMap) {
    let guard = match children.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for slot in guard.values() {
        let mut slot = match slot.lock() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(mut child) = slot.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn worker_loop(shared: Shared, rx: Receiver<Job>) {
    while let Ok(job) = rx.recv() {
        if shared.cancel.load(Ordering::SeqCst) {
            break;
        }
        run_job(&shared, &job);
        if shared.pending.fetch_sub(1, Ordering::SeqCst) == 1 {
            let _ = shared.tx.send(EngineEvent::BatchDone {
                elapsed_ms: shared.started.elapsed().as_millis(),
            });
        }
    }
}

enum JobError {
    Cancelled,
    Failed(String),
}

fn run_job(shared: &Shared, job: &Job) {
    let result = execute_job(shared, job);
    if let Err(error) = result {
        let _ = fs::remove_file(&job.temp_out);
        cleanup_passlog(job);
        if let JobError::Failed(message) = error {
            let _ = shared.tx.send(EngineEvent::Failed {
                id: job.id,
                error: message,
            });
        }
    }
}

fn execute_job(shared: &Shared, job: &Job) -> Result<(), JobError> {
    let job_started = Instant::now();

    if util::paths_equal(&job.input, &job.final_out) {
        return Err(JobError::Failed(
            "Output would overwrite the source. Add a suffix or pick another output folder."
                .to_string(),
        ));
    }

    if job.on_exists == Exists::Skip && job.final_out.exists() {
        let _ = shared.tx.send(EngineEvent::Skipped {
            id: job.id,
            reason: "Output already exists".to_string(),
        });
        return Ok(());
    }

    if let Some(parent) = job.final_out.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            JobError::Failed(format!("Could not create output folder: {error}"))
        })?;
    }
    let _ = fs::remove_file(&job.temp_out);

    let src_ext = util::extension_of(&job.input);
    let meta = match job.kind {
        MediaKind::Video => probe::probe(&shared.ffmpeg, &job.input, MediaKind::Video),
        MediaKind::Image => probe::probe(&shared.ffmpeg, &job.input, MediaKind::Image),
    };
    if let Some(parent) = job.temp_out.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            JobError::Failed(format!("Could not create output folder: {error}"))
        })?;
    }
    let passlog = job.passlog_dir.join(format!("pass{}", job.id));

    let plan: EncodePlan = match &job.spec {
        EncodeSpec::Image(settings) => command::build_image(
            &job.input,
            &job.temp_out,
            settings,
            &job.edits.image,
            &src_ext,
            &shared.ffmpeg.encoders,
        )
        .map_err(JobError::Failed)?,
        EncodeSpec::Video(settings) => command::build_video(
            &job.input,
            &job.temp_out,
            settings,
            &job.edits.video,
            &src_ext,
            &meta,
            &shared.ffmpeg.encoders,
            &passlog,
        )
        .map_err(JobError::Failed)?,
    };

    let pass_count = if plan.pass2.is_some() { 2 } else { 1 };
    let _ = shared.tx.send(EngineEvent::Started {
        id: job.id,
        pass_count,
    });

    if let Some(pass2) = &plan.pass2 {
        run_pass(shared, job.id, &plan.pass1, plan.duration_s, 1, 0.0, 0.4)?;
        run_pass(shared, job.id, pass2, plan.duration_s, 2, 0.4, 1.0)?;
    } else {
        run_pass(shared, job.id, &plan.pass1, plan.duration_s, 1, 0.0, 1.0)?;
    }

    cleanup_passlog(job);

    let out_size = fs::metadata(&job.temp_out)
        .map(|metadata| metadata.len())
        .map_err(|error| JobError::Failed(format!("Output file is missing: {error}")))?;
    let in_size = fs::metadata(&job.input)
        .map(|metadata| metadata.len())
        .unwrap_or(0);

    let format_changed = !util::same_output_format(&job.input, &job.final_out);
    if job.keep_only_if_smaller && !format_changed && in_size > 0 && out_size >= in_size {
        let _ = fs::remove_file(&job.temp_out);
        let _ = shared.tx.send(EngineEvent::Skipped {
            id: job.id,
            reason: "Same-format output would be larger than the original".to_string(),
        });
        return Ok(());
    }

    let mut final_out = job.final_out.clone();
    if final_out.exists() {
        match job.on_exists {
            Exists::Skip => {
                let _ = fs::remove_file(&job.temp_out);
                let _ = shared.tx.send(EngineEvent::Skipped {
                    id: job.id,
                    reason: "Output already exists".to_string(),
                });
                return Ok(());
            }
            Exists::Overwrite => {
                fs::remove_file(&final_out).map_err(|error| {
                    JobError::Failed(format!("Could not overwrite existing output: {error}"))
                })?;
            }
            Exists::Rename => {
                final_out = util::unique_path(&final_out);
            }
        }
    }

    fs::rename(&job.temp_out, &final_out)
        .map_err(|error| JobError::Failed(format!("Could not move output into place: {error}")))?;
    if job.preserve_timestamps {
        let _ = util::copy_modified_times(&job.input, &final_out);
    }
    util::clear_quarantine(&final_out);

    let _ = shared.tx.send(EngineEvent::Finished {
        id: job.id,
        out_path: final_out,
        out_size,
        elapsed_ms: job_started.elapsed().as_millis(),
    });
    Ok(())
}

fn run_pass(
    shared: &Shared,
    id: u64,
    args: &[OsString],
    duration: Option<f64>,
    pass: u8,
    base: f32,
    span: f32,
) -> Result<(), JobError> {
    let mut command = Command::new(&shared.ffmpeg.ffmpeg);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|error| JobError::Failed(format!("Could not start ffmpeg: {error}")))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    {
        let mut guard = shared
            .children
            .lock()
            .map_err(|_| JobError::Failed("Internal worker lock failed".to_string()))?;
        guard.insert(id, slot.clone());
    }
    *slot
        .lock()
        .map_err(|_| JobError::Failed("Internal worker lock failed".to_string()))? = Some(child);

    let errors = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let progress_handle = stdout.map(|stdout| {
        spawn_progress_reader(stdout, shared.tx.clone(), id, duration, pass, base, span)
    });
    let error_handle = stderr.map(|stderr| spawn_error_reader(stderr, errors.clone()));

    let mut wait_error: Option<String> = None;
    let status = loop {
        if shared.cancel.load(Ordering::SeqCst) {
            if let Ok(mut guard) = slot.lock()
                && let Some(mut child) = guard.take()
            {
                let _ = child.kill();
                let _ = child.wait();
            }
            break None;
        }

        let mut guard = match slot.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let Some(child) = guard.as_mut() else {
            break None;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                guard.take();
                break Some(status);
            }
            Ok(None) => {}
            Err(error) => {
                guard.take();
                wait_error = Some(error.to_string());
                break None;
            }
        }
        drop(guard);
        thread::sleep(Duration::from_millis(25));
    };

    if let Ok(mut guard) = shared.children.lock() {
        guard.remove(&id);
    }
    if let Some(handle) = progress_handle {
        let _ = handle.join();
    }
    if let Some(handle) = error_handle {
        let _ = handle.join();
    }

    if shared.cancel.load(Ordering::SeqCst) {
        return Err(JobError::Cancelled);
    }
    if let Some(error) = wait_error {
        return Err(JobError::Failed(error));
    }

    match status {
        Some(status) if status.success() => Ok(()),
        Some(status) => {
            let tail = errors
                .lock()
                .map(|buffer| buffer.iter().cloned().collect::<Vec<_>>().join("\n"))
                .unwrap_or_default();
            let code = status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "signal".to_string());
            let mut message = format!("ffmpeg exited with status {code}");
            if !tail.trim().is_empty() {
                message.push_str(":\n");
                message.push_str(tail.trim());
            }
            Err(JobError::Failed(truncate(&message, 900)))
        }
        None => Err(JobError::Failed("ffmpeg stopped unexpectedly".to_string())),
    }
}

fn spawn_progress_reader<R: Read + Send + 'static>(
    reader: R,
    tx: Sender<EngineEvent>,
    id: u64,
    duration: Option<f64>,
    pass: u8,
    base: f32,
    span: f32,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut out_seconds = 0.0_f64;
        let mut speed: Option<f32> = None;

        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "out_time_us" => {
                    if let Ok(micros) = value.parse::<f64>() {
                        out_seconds = micros / 1_000_000.0;
                    }
                }
                "out_time_ms" => {
                    if out_seconds == 0.0
                        && let Ok(micros) = value.parse::<f64>()
                    {
                        out_seconds = micros / 1_000_000.0;
                    }
                }
                "out_time" => {
                    if let Some(seconds) = parse_time_value(value) {
                        out_seconds = seconds;
                    }
                }
                "speed" => {
                    speed = value.trim_end_matches('x').parse::<f32>().ok();
                }
                "progress" => {
                    let local = duration
                        .filter(|value| *value > 0.0)
                        .map(|value| (out_seconds / value).clamp(0.0, 1.0) as f32)
                        .unwrap_or(0.0);
                    let fraction = if value == "end" {
                        base + span
                    } else {
                        base + local * span
                    };
                    let _ = tx.send(EngineEvent::Progress {
                        id,
                        fraction: fraction.clamp(0.0, 1.0),
                        speed,
                        pass,
                    });
                }
                _ => {}
            }
        }
    })
}

fn spawn_error_reader<R: Read + Send + 'static>(
    reader: R,
    buffer: Arc<Mutex<VecDeque<String>>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if let Ok(mut buffer) = buffer.lock() {
                if buffer.len() >= 40 {
                    buffer.pop_front();
                }
                buffer.push_back(line);
            }
        }
    })
}

fn parse_time_value(value: &str) -> Option<f64> {
    let mut parts = value.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut truncated: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        truncated.push('…');
    }
    truncated
}

fn cleanup_passlog(job: &Job) {
    let prefix = format!("pass{}", job.id);
    let Ok(entries) = fs::read_dir(&job.passlog_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_timestamps() {
        assert_eq!(parse_time_value("00:00:02.500000"), Some(2.5));
        assert_eq!(parse_time_value("01:02:03.25"), Some(3723.25));
        assert_eq!(parse_time_value("nope"), None);
    }

    #[test]
    fn truncates_errors() {
        let message = "x".repeat(1200);
        assert_eq!(truncate(&message, 10).chars().count(), 11);
    }
}
