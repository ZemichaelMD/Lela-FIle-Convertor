use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lela_file_convertor::app::{BulkRenameState, LelaApp, StatusFilter};
use lela_file_convertor::core::ffmpeg::Ffmpeg;
use lela_file_convertor::core::model::{
    Exists, FileItem, ImageFormat, JobStatus, MediaKind, Settings, VideoCodec,
};
use lela_file_convertor::core::presets::builtins;

fn work_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "lela-app-{}-{nanos}-{sequence}",
        std::process::id()
    ))
}

fn generate(ffmpeg: &Ffmpeg, args: &[&str]) {
    let status = Command::new(&ffmpeg.ffmpeg)
        .args(args)
        .status()
        .expect("run ffmpeg fixture generation");
    assert!(status.success(), "fixture ffmpeg failed: {args:?}");
}

#[test]
fn app_converts_a_scanned_folder_and_marks_files_done() {
    let Some(ffmpeg) = Ffmpeg::detect(None) else {
        eprintln!("skipping app flow test: ffmpeg not found");
        return;
    };
    if !ffmpeg.has("mjpeg") || !ffmpeg.has("libx264") {
        eprintln!("skipping app flow test: build lacks mjpeg or libx264");
        return;
    }

    let root = work_dir();
    let input_dir = root.join("in");
    let output_dir = root.join("out");
    fs::create_dir_all(&input_dir).unwrap();
    fs::create_dir_all(&output_dir).unwrap();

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
            "testsrc2=size=640x360",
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
            "testsrc2=size=320x180:rate=24",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            video_in.to_str().unwrap(),
        ],
    );

    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    app.ffmpeg = Some(Arc::new(ffmpeg));
    app.settings.images.output.custom_dir = Some(output_dir.clone());
    app.settings.videos.output.custom_dir = Some(output_dir.clone());
    app.settings.images.output.suffix.clear();
    app.settings.videos.output.suffix.clear();
    app.settings.images.output.on_exists = Exists::Overwrite;
    app.settings.videos.output.on_exists = Exists::Overwrite;
    app.settings.images.output.delete_original = true;
    app.settings.videos.output.delete_original = true;
    app.settings.images.target = ImageFormat::Jpeg;
    app.settings.images.quality = 70;
    app.settings.images.keep_only_if_smaller = false;
    app.settings.videos.codec = VideoCodec::H264;
    app.settings.videos.keep_only_if_smaller = false;
    app.settings.image_workers = 1;
    app.settings.video_workers = 1;

    app.load_folder(input_dir.clone());
    assert_eq!(app.files.len(), 2);
    assert!(app.files.iter().all(|file| file.selected));

    let visible = app.visible_indices();
    let first = app.files[visible[0]].id;
    let second = app.files[visible[1]].id;
    app.set_all_selected(false);
    app.mark_file(first, &visible, false, false);
    assert_eq!(app.marked_visible_count(), 1);
    assert_eq!(app.included_count(), 0);
    app.select_marked_visible();
    assert_eq!(app.included_count(), 1);
    app.mark_file(second, &visible, true, false);
    assert_eq!(app.marked_visible_count(), 2);
    app.select_marked_visible();
    assert_eq!(app.included_count(), 2);
    app.mark_file(second, &visible, false, true);
    assert_eq!(app.marked_visible_count(), 1);
    app.mark_file(second, &visible, false, true);
    assert_eq!(app.marked_visible_count(), 0);
    app.mark_file(second, &visible, false, true);
    app.select_marked_visible();
    assert_eq!(app.included_count(), 1);
    app.set_all_selected(true);

    app.start_batch();
    assert!(!app.is_running(), "destructive settings must ask first");
    assert!(app.dialogs.confirm_preflight.is_some());
    app.dialogs.confirm_preflight = None;
    app.begin_batch(true);
    assert!(app.is_running(), "batch should be running");

    let deadline = Instant::now() + Duration::from_secs(60);
    while app.is_running() && Instant::now() < deadline {
        app.drain_engine();
        std::thread::sleep(Duration::from_millis(25));
    }

    assert!(!app.is_running(), "batch timed out");
    let problems: Vec<String> = app
        .files
        .iter()
        .filter_map(|file| match &file.status {
            JobStatus::Failed { error } => Some(format!("{}: {error}", file.file_name())),
            JobStatus::Skipped { reason } => {
                Some(format!("{} skipped: {reason}", file.file_name()))
            }
            _ => None,
        })
        .collect();
    assert!(problems.is_empty(), "batch problems: {problems:?}");
    assert_eq!(app.stats().done, 2);

    let image_out = output_dir.join("still.jpg");
    let video_out = output_dir.join("clip.mp4");
    assert!(image_out.exists(), "missing {}", image_out.display());
    assert!(video_out.exists(), "missing {}", video_out.display());
    assert!(
        !image_in.exists(),
        "converted image original was not deleted"
    );
    assert!(
        !video_in.exists(),
        "converted video original was not deleted"
    );
    assert!(matches!(
        app.files
            .iter()
            .find(|file| file.kind == MediaKind::Image)
            .map(|file| &file.status),
        Some(JobStatus::Done { .. })
    ));
    assert!((app.batch_progress() - 1.0).abs() < f32::EPSILON);

    app.toggle_theme(&ctx);
    assert_eq!(
        app.settings.theme,
        lela_file_convertor::core::model::ThemeMode::Light
    );
    app.toggle_theme(&ctx);
    assert_eq!(
        app.settings.theme,
        lela_file_convertor::core::model::ThemeMode::Dark
    );

    app.files[0].selected = true;
    app.files[1].selected = false;
    app.remove_selected();
    assert_eq!(app.files.len(), 1);
    assert!(app.batch_total == 0);

    app.clear_files();
    assert!(app.files.is_empty());
    assert!(app.scan_roots.is_empty());

    app.settings = Settings::default();
    app.presets = builtins();
    let photo = app
        .presets
        .iter()
        .position(|preset| preset.name == "Web photos")
        .unwrap();
    app.apply_image_preset(photo);
    assert_eq!(app.settings.images.target, ImageFormat::WebP);
    assert_eq!(app.active_image_preset(), Some(photo));
    app.settings.images.quality = 33;
    assert_eq!(app.active_image_preset(), None);

    let video = app
        .presets
        .iter()
        .position(|preset| preset.name == "Web video")
        .unwrap();
    app.apply_video_preset(video);
    assert_eq!(app.active_video_preset(), Some(video));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn filters_by_status_and_deletes_converted_originals() {
    let root = work_dir();
    fs::create_dir_all(&root).unwrap();
    let photo = root.join("photo.png");
    let clip = root.join("clip.mp4");
    fs::write(&photo, b"not a real image").unwrap();
    fs::write(&clip, b"not a real video").unwrap();
    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    app.load_folder(root.clone());
    assert_eq!(app.files.len(), 2);
    let photo_output = root.join("photo_out.jpg");
    let clip_output = root.join("clip_out.mp4");
    fs::write(&photo_output, b"converted photo").unwrap();
    fs::write(&clip_output, b"converted clip").unwrap();
    app.settings.images.output.reuse_original_name = false;
    app.settings.videos.output.reuse_original_name = false;
    assert!(app.files.iter().all(|file| file.selected));

    app.files[0].status = JobStatus::Done { out_size: 6 };
    app.files[0].out_path = Some(photo_output);
    app.status_filter = StatusFilter::Done;
    assert_eq!(app.visible_indices().len(), 1);
    app.status_filter = StatusFilter::Queued;
    assert!(app.visible_indices().is_empty());

    app.status_filter = StatusFilter::All;
    app.files[1].status = JobStatus::Done { out_size: 6 };
    app.files[1].out_path = Some(clip_output);
    app.set_all_selected(true);
    assert_eq!(app.deletable_originals_count(), 2);

    app.search = "photo".to_string();
    assert_eq!(app.deletable_originals_count(), 1);
    app.delete_selected_originals();
    assert!(!photo.exists(), "filtered photo original was not deleted");
    assert!(clip.exists(), "clip outside the filter was deleted");

    app.search.clear();
    assert_eq!(app.deletable_originals_count(), 1);
    app.delete_selected_originals();
    assert!(!clip.exists(), "clip original was not deleted");
    assert!(app.files.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn removal_respects_search_and_filters() {
    let root = work_dir();
    fs::create_dir_all(&root).unwrap();
    let first = root.join("alpha.png");
    let second = root.join("beta.png");
    fs::write(&first, b"one").unwrap();
    fs::write(&second, b"two").unwrap();

    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    app.load_folder(root.clone());
    assert_eq!(app.files.len(), 2);
    app.set_all_selected(false);
    app.search = "beta".to_string();
    app.set_all_selected(true);
    assert_eq!(app.selected_visible_count(), 1);
    app.remove_selected();
    assert_eq!(app.files.len(), 1);
    assert_eq!(app.files[0].file_name(), "alpha.png");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn combines_multiple_folders() {
    let root = work_dir();
    let first = root.join("first");
    let second = root.join("second");
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    fs::write(first.join("a.png"), b"a").unwrap();
    fs::write(second.join("b.mp4"), b"b").unwrap();

    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    app.add_folders(vec![first.clone(), second.clone()]);
    assert_eq!(app.files.len(), 2);
    assert_eq!(app.scan_roots.len(), 2);
    assert!(app.files.iter().any(|file| file.rel.starts_with("first")));
    assert!(app.files.iter().any(|file| file.rel.starts_with("second")));
    app.rescan();
    assert_eq!(app.files.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn flags_files_matching_output_naming() {
    let root = work_dir();
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("photo_min.jpg"), b"converted").unwrap();
    fs::write(root.join("original.jpg"), b"original").unwrap();

    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    app.settings.images.output.suffix = "_min".to_string();
    app.load_folder(root.clone());
    assert_eq!(app.files.len(), 2);
    let flagged = app
        .files
        .iter()
        .find(|file| file.file_name() == "photo_min.jpg")
        .unwrap();
    assert!(!flagged.selected);
    assert!(app.looks_like_output(flagged));
    let original = app
        .files
        .iter()
        .find(|file| file.file_name() == "original.jpg")
        .unwrap();
    assert!(original.selected);
    assert!(!app.looks_like_output(original));
    assert_eq!(app.dialogs.review_outputs.as_ref().map(Vec::len), Some(1));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn bulk_rename_renames_outputs_and_updates_the_item() {
    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    let root = work_dir();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("photo.jpg");
    let output = root.join("photo_min.jpg");
    fs::write(&output, b"output").unwrap();
    app.files.push(FileItem {
        id: 1,
        path: source,
        rel: PathBuf::from("photo.jpg"),
        kind: MediaKind::Image,
        sort_name: "photo_min.jpg".into(),
        in_size: 6,
        meta: None,
        status: JobStatus::Done { out_size: 6 },
        selected: true,
        marked: false,
        allow_reconvert: false,
        out_path: Some(output.clone()),
    });

    let state = BulkRenameState::new(String::new(), "_min".into());
    let plan = app.bulk_rename_plan(&state);
    assert_eq!(plan.ready_count(), 1);
    assert_eq!(plan.problem_count(), 0);
    assert!(plan.can_apply());

    app.apply_bulk_rename(&state);
    let renamed = root.join("photo.jpg");
    assert!(renamed.exists());
    assert!(!output.exists());
    assert_eq!(app.files[0].out_path.as_ref(), Some(&renamed));
    assert_eq!(app.files[0].display_name(), "photo.jpg");
}

#[test]
fn bulk_rename_blocks_overwriting_an_existing_file() {
    let ctx = eframe::egui::Context::default();
    let mut app = LelaApp::initialize(&ctx);
    app.settings = Settings::default();
    let root = work_dir();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("photo.jpg");
    let output = root.join("photo_min.jpg");
    fs::write(&source, b"original").unwrap();
    fs::write(&output, b"output").unwrap();
    app.files.push(FileItem {
        id: 1,
        path: source.clone(),
        rel: PathBuf::from("photo.jpg"),
        kind: MediaKind::Image,
        sort_name: "photo_min.jpg".into(),
        in_size: 6,
        meta: None,
        status: JobStatus::Done { out_size: 6 },
        selected: true,
        marked: false,
        allow_reconvert: false,
        out_path: Some(output.clone()),
    });

    let state = BulkRenameState::new(String::new(), "_min".into());
    let plan = app.bulk_rename_plan(&state);
    assert_eq!(plan.ready_count(), 0);
    assert_eq!(plan.problem_count(), 1);
    assert!(!plan.can_apply());

    app.apply_bulk_rename(&state);
    assert!(source.exists());
    assert!(output.exists());
    assert_eq!(fs::read(&source).unwrap(), b"original");
    assert_eq!(fs::read(&output).unwrap(), b"output");
}
