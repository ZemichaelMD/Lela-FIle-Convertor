use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lela_file_convertor::core::command;
use lela_file_convertor::core::engine::{EncodeSpec, Engine, EngineEvent, Job};
use lela_file_convertor::core::ffmpeg::Ffmpeg;
use lela_file_convertor::core::model::{
    AudioMode, Container, CropRect, Exists, ImageEdits, ImageFormat, ImageSettings, MediaEdits,
    MediaKind, RateMode, Resize, ResizeMode, VideoCodec, VideoEdits, VideoSettings,
};
use lela_file_convertor::core::probe;
use lela_file_convertor::core::util;

fn work_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("lela-{label}-{}-{nanos}", std::process::id()))
}

fn generate(ffmpeg: &Ffmpeg, args: &[&str]) {
    let status = Command::new(&ffmpeg.ffmpeg)
        .args(args)
        .status()
        .expect("run ffmpeg fixture generation");
    assert!(status.success(), "fixture ffmpeg failed: {args:?}");
}

fn job(
    id: u64,
    input: PathBuf,
    final_out: PathBuf,
    kind: MediaKind,
    spec: EncodeSpec,
    passlog_dir: &Path,
) -> Job {
    Job {
        id,
        temp_out: util::temp_path(&final_out),
        input,
        final_out,
        kind,
        edits: MediaEdits::default(),
        spec,
        passlog_dir: passlog_dir.to_path_buf(),
        on_exists: Exists::Overwrite,
        keep_only_if_smaller: false,
        preserve_timestamps: true,
    }
}

fn run_batch(ffmpeg: Arc<Ffmpeg>, jobs: Vec<Job>) -> (usize, Vec<String>) {
    let engine = Engine::start(ffmpeg, jobs, 1, 1);
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut finished = 0;
    let mut failures = Vec::new();
    let mut done = false;

    while !done && Instant::now() < deadline {
        for event in engine.poll() {
            match event {
                EngineEvent::Finished { .. } => finished += 1,
                EngineEvent::Failed { error, .. } => failures.push(error),
                EngineEvent::Skipped { reason, .. } => failures.push(format!("skipped: {reason}")),
                EngineEvent::BatchDone { .. } => done = true,
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(done, "batch did not finish before timeout");
    (finished, failures)
}

#[test]
fn encodes_an_image_and_a_video_batch() {
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping encode smoke test: ffmpeg not found");
        return;
    };
    if !ffmpeg.has("libwebp") || !ffmpeg.has("libx264") {
        eprintln!("skipping encode smoke test: build lacks libwebp or libx264");
        return;
    }

    let root = work_dir("batch");
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    let log_dir = root.join("logs");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    let image_in = input_dir.join("still.png");
    let video_in = input_dir.join("clip.mp4");
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=960x540",
            "-frames:v",
            "1",
            image_in.to_str().unwrap(),
        ],
    );
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440",
            "-t",
            "2",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            video_in.to_str().unwrap(),
        ],
    );

    let image_out = output_dir.join("still.webp");
    let video_out = output_dir.join("clip.mp4");

    let image_settings = ImageSettings {
        target: ImageFormat::WebP,
        quality: 70,
        resize: Resize {
            mode: ResizeMode::LongEdge,
            value: 640,
        },
        ..Default::default()
    };
    let video_settings = VideoSettings {
        container: Container::Mp4,
        codec: VideoCodec::H264,
        rate_mode: RateMode::Crf,
        crf: 30,
        max_height: Some(360),
        audio: AudioMode::Aac,
        audio_bitrate_kbps: 64,
        ..Default::default()
    };

    let jobs = vec![
        job(
            1,
            image_in.clone(),
            image_out.clone(),
            MediaKind::Image,
            EncodeSpec::Image(image_settings),
            &log_dir,
        ),
        job(
            2,
            video_in.clone(),
            video_out.clone(),
            MediaKind::Video,
            EncodeSpec::Video(video_settings),
            &log_dir,
        ),
    ];

    let (finished, failures) = run_batch(Arc::new(ffmpeg.clone()), jobs);
    assert!(failures.is_empty(), "batch failures: {failures:?}");
    assert_eq!(finished, 2);
    assert!(image_out.exists(), "image output missing");
    assert!(video_out.exists(), "video output missing");
    assert!(
        fs::metadata(&image_out).unwrap().len() < fs::metadata(&image_in).unwrap().len(),
        "WebP should be smaller than the PNG fixture"
    );

    let meta = probe::probe(&ffmpeg, &video_out, MediaKind::Video);
    assert_eq!(meta.video_codec.as_deref(), Some("h264"));
    assert!(meta.width.unwrap_or(u32::MAX) <= 640);
    assert!(meta.height.unwrap_or(u32::MAX) <= 360);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn two_pass_target_size_lands_near_the_request() {
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping target-size test: ffmpeg not found");
        return;
    };
    if !ffmpeg.has("libx264") {
        eprintln!("skipping target-size test: build lacks libx264");
        return;
    }

    let root = work_dir("target");
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    let log_dir = root.join("logs");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    let video_in = input_dir.join("clip.mp4");
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30",
            "-t",
            "3",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            video_in.to_str().unwrap(),
        ],
    );

    let video_out = output_dir.join("small.mp4");
    let settings = VideoSettings {
        container: Container::Mp4,
        codec: VideoCodec::H264,
        rate_mode: RateMode::TargetSize,
        target_mib: 0.4,
        audio: AudioMode::None,
        ..Default::default()
    };

    let jobs = vec![job(
        1,
        video_in,
        video_out.clone(),
        MediaKind::Video,
        EncodeSpec::Video(settings),
        &log_dir,
    )];

    let (finished, failures) = run_batch(Arc::new(ffmpeg), jobs);
    assert!(failures.is_empty(), "target-size failures: {failures:?}");
    assert_eq!(finished, 1);

    let size = fs::metadata(&video_out).unwrap().len();
    let target = (0.4 * 1024.0 * 1024.0) as u64;
    assert!(
        size > target / 3 && size < target * 3 / 2,
        "target size off: {size} bytes vs {target}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn bitrate_math_matches_expected_sample() {
    let kbps = command::target_video_kbps(10.0, 60.0, 128);
    assert!(kbps > 1150 && kbps < 1300, "unexpected bitrate: {kbps}");
}

#[test]
fn encodes_an_avif_still() {
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping AVIF test: ffmpeg not found");
        return;
    };
    if !ffmpeg.has("libaom-av1") {
        eprintln!("skipping AVIF test: build lacks libaom-av1");
        return;
    }

    let root = work_dir("avif");
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    let log_dir = root.join("logs");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    let image_in = input_dir.join("still.png");
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360",
            "-frames:v",
            "1",
            image_in.to_str().unwrap(),
        ],
    );

    let image_out = output_dir.join("still.avif");
    let settings = ImageSettings {
        target: ImageFormat::Avif,
        quality: 55,
        resize: Resize {
            mode: ResizeMode::LongEdge,
            value: 320,
        },
        ..Default::default()
    };
    let jobs = vec![job(
        1,
        image_in,
        image_out.clone(),
        MediaKind::Image,
        EncodeSpec::Image(settings),
        &log_dir,
    )];

    let (finished, failures) = run_batch(Arc::new(ffmpeg.clone()), jobs);
    assert!(failures.is_empty(), "AVIF failures: {failures:?}");
    assert_eq!(finished, 1);
    let meta = probe::probe(&ffmpeg, &image_out, MediaKind::Image);
    assert_eq!(meta.video_codec.as_deref(), Some("av1"));
    assert!(meta.width.unwrap_or(u32::MAX) <= 320);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn applies_image_crop_and_rotation() {
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping image edit test: ffmpeg not found");
        return;
    };
    if !ffmpeg.has("libx264") {
        eprintln!("skipping image edit test: build lacks libx264");
        return;
    }
    let root = work_dir("image-edits");
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    let log_dir = root.join("logs");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    let input = input_dir.join("wide.png");
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=orange:size=200x100",
            "-frames:v",
            "1",
            input.to_str().unwrap(),
        ],
    );
    let output = output_dir.join("edited.png");
    let mut image_job = job(
        1,
        input.clone(),
        output.clone(),
        MediaKind::Image,
        EncodeSpec::Image(ImageSettings {
            target: ImageFormat::Png,
            ..Default::default()
        }),
        &log_dir,
    );
    image_job.edits.image = ImageEdits {
        rotation_deg: 90,
        crop: Some(CropRect {
            x: 0.1,
            y: 0.2,
            w: 0.5,
            h: 0.6,
        }),
    };

    let (finished, failures) = run_batch(Arc::new(ffmpeg.clone()), vec![image_job]);
    assert!(failures.is_empty(), "image edit failures: {failures:?}");
    assert_eq!(finished, 1);
    let meta = probe::probe(&ffmpeg, &output, MediaKind::Image);
    assert_eq!(meta.width, Some(50));
    assert_eq!(meta.height, Some(120));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn applies_video_trim() {
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping video trim test: ffmpeg not found");
        return;
    };
    if !ffmpeg.has("libx264") {
        eprintln!("skipping video trim test: build lacks libx264");
        return;
    }
    let root = work_dir("video-trim");
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    let log_dir = root.join("logs");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    let input = input_dir.join("clip.mp4");
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=30",
            "-t",
            "2",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            input.to_str().unwrap(),
        ],
    );
    let output = output_dir.join("trimmed.mp4");
    let mut video_job = job(
        1,
        input.clone(),
        output.clone(),
        MediaKind::Video,
        EncodeSpec::Video(VideoSettings {
            container: Container::Mp4,
            codec: VideoCodec::H264,
            rate_mode: RateMode::Crf,
            crf: 30,
            audio: AudioMode::None,
            ..Default::default()
        }),
        &log_dir,
    );
    video_job.edits.video = VideoEdits {
        trim_start_s: Some(0.5),
        trim_end_s: Some(1.5),
    };

    let (finished, failures) = run_batch(Arc::new(ffmpeg.clone()), vec![video_job]);
    assert!(failures.is_empty(), "video trim failures: {failures:?}");
    assert_eq!(finished, 1);
    let meta = probe::probe(&ffmpeg, &output, MediaKind::Video);
    let duration = meta.duration_s.unwrap_or(0.0);
    assert!(
        (0.8..=1.2).contains(&duration),
        "trimmed duration was {duration:.2}s"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn converts_heic_to_jpeg_even_when_the_jpeg_is_larger() {
    if !cfg!(target_os = "macos") || !Path::new("/usr/bin/sips").exists() {
        eprintln!("skipping HEIC test: sips is only available on macOS");
        return;
    }
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping HEIC test: ffmpeg not found");
        return;
    };
    let root = work_dir("heic");
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    let log_dir = root.join("logs");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    let png = input_dir.join("photo.png");
    generate(
        &ffmpeg,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=1",
            "-frames:v",
            "1",
            png.to_str().unwrap(),
        ],
    );
    let input = input_dir.join("photo.heic");
    let status = Command::new("/usr/bin/sips")
        .args(["-s", "format", "heic"])
        .arg(&png)
        .arg("--out")
        .arg(&input)
        .status()
        .expect("run sips HEIC conversion");
    assert!(status.success(), "could not create HEIC fixture");
    assert!(input.exists(), "HEIC fixture missing");

    let input_meta = probe::probe(&ffmpeg, &input, MediaKind::Image);
    assert_eq!(input_meta.width, Some(640));
    assert_eq!(input_meta.height, Some(360));

    let output = output_dir.join("photo.jpg");
    let image_job = job(
        1,
        input.clone(),
        output.clone(),
        MediaKind::Image,
        EncodeSpec::Image(ImageSettings {
            target: ImageFormat::Keep,
            quality: 100,
            keep_only_if_smaller: true,
            ..Default::default()
        }),
        &log_dir,
    );
    let (finished, failures) = run_batch(Arc::new(ffmpeg.clone()), vec![image_job]);
    assert!(
        failures.is_empty(),
        "HEIC conversion failures: {failures:?}"
    );
    assert_eq!(finished, 1);
    assert!(output.exists(), "HEIC conversion produced no JPEG");
    let in_size = fs::metadata(&input).unwrap().len();
    let out_size = fs::metadata(&output).unwrap().len();
    assert!(
        out_size > in_size,
        "test must exercise the larger-output path: {in_size} -> {out_size}"
    );
    let output_meta = probe::probe(&ffmpeg, &output, MediaKind::Image);
    assert_eq!(output_meta.width, Some(640));
    assert_eq!(output_meta.height, Some(360));
    let _ = fs::remove_dir_all(&root);
}
