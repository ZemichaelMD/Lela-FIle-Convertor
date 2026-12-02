use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::core::engine::{EncodeSpec, Engine, EngineEvent, Job};
use crate::core::ffmpeg::Ffmpeg;
use crate::core::model::{Exists, FileItem, JobStatus, MediaEdits, MediaKind, MediaMeta, Settings};
use crate::core::persist;
use crate::core::presets::{self, Preset, PresetCategory};
use crate::core::probe;
use crate::core::scan::{self, ScannedFile};
use crate::core::util;
use crate::ui::icons;
use crate::ui::theme;
use crate::ui::thumbnails::ThumbnailManager;
use crate::ui::video_preview::VideoPreview;
use crate::ui::{
    batch_bar, dialogs, file_list, inspector, selection_bar, settings_panel, title_bar, toolbar,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Images,
    Videos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindFilter {
    All,
    Images,
    Videos,
}

impl KindFilter {
    fn matches(self, kind: MediaKind) -> bool {
        match self {
            Self::All => true,
            Self::Images => kind == MediaKind::Image,
            Self::Videos => kind == MediaKind::Video,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    All,
    Ready,
    Queued,
    Running,
    Done,
    Issues,
}

impl StatusFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Any status",
            Self::Ready => "Ready",
            Self::Queued => "Queued",
            Self::Running => "Converting",
            Self::Done => "Done",
            Self::Issues => "Issues",
        }
    }

    fn matches(self, status: &JobStatus) -> bool {
        match self {
            Self::All => true,
            Self::Ready => matches!(status, JobStatus::Pending),
            Self::Queued => matches!(status, JobStatus::Queued),
            Self::Running => matches!(status, JobStatus::Running { .. }),
            Self::Done => matches!(status, JobStatus::Done { .. }),
            Self::Issues => matches!(
                status,
                JobStatus::Failed { .. } | JobStatus::Skipped { .. } | JobStatus::Cancelled
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Kind,
    Size,
    Status,
}

pub struct SortState {
    pub key: SortKey,
    pub ascending: bool,
}

impl Default for SortState {
    fn default() -> Self {
        Self {
            key: SortKey::Name,
            ascending: true,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub done: usize,
    pub failed: usize,
    pub skipped: usize,
    pub cancelled: usize,
    pub running: usize,
    pub queued: usize,
    pub pending: usize,
    pub selected: usize,
    pub selected_size: u64,
    pub saved: u64,
    pub out_total: u64,
}

impl Stats {
    pub fn saved_percent(&self) -> f64 {
        let in_total = self.saved + self.out_total;
        if in_total == 0 {
            0.0
        } else {
            self.saved as f64 / in_total as f64 * 100.0
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Preflight {
    pub delete_originals: usize,
    pub overwrite_outputs: usize,
    pub reuse_names: usize,
}

#[derive(Clone, Debug)]
pub struct BulkRenameState {
    pub remove_prefix: String,
    pub remove_suffix: String,
    pub find: String,
    pub replace: String,
    pub add_prefix: String,
    pub add_suffix: String,
    pub default_prefix: String,
    pub default_suffix: String,
}

impl BulkRenameState {
    pub fn new(default_prefix: String, default_suffix: String) -> Self {
        Self {
            remove_prefix: default_prefix.clone(),
            remove_suffix: default_suffix.clone(),
            find: String::new(),
            replace: String::new(),
            add_prefix: String::new(),
            add_suffix: String::new(),
            default_prefix,
            default_suffix,
        }
    }

    pub fn reset_to_output_naming(&mut self) {
        self.remove_prefix = self.default_prefix.clone();
        self.remove_suffix = self.default_suffix.clone();
        self.find.clear();
        self.replace.clear();
        self.add_prefix.clear();
        self.add_suffix.clear();
    }

    pub fn clear_rules(&mut self) {
        self.remove_prefix.clear();
        self.remove_suffix.clear();
        self.find.clear();
        self.replace.clear();
        self.add_prefix.clear();
        self.add_suffix.clear();
    }
}

#[derive(Clone, Debug)]
pub struct BulkRenameRow {
    pub id: u64,
    pub source: PathBuf,
    pub target: Option<PathBuf>,
    pub is_output: bool,
    pub current_name: String,
    pub new_name: String,
    pub changed: bool,
    pub issue: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct BulkRenamePlan {
    pub rows: Vec<BulkRenameRow>,
    pub unchanged: usize,
    pub field_error: Option<String>,
}

impl BulkRenamePlan {
    pub fn ready_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.changed && row.target.is_some() && row.issue.is_none())
            .count()
    }

    pub fn problem_count(&self) -> usize {
        self.rows.iter().filter(|row| row.issue.is_some()).count()
    }

    pub fn can_apply(&self) -> bool {
        self.field_error.is_none() && self.problem_count() == 0 && self.ready_count() > 0
    }
}

fn validate_rename_fields(state: &BulkRenameState) -> Option<String> {
    for (label, value) in [
        ("Remove prefix", &state.remove_prefix),
        ("Remove suffix", &state.remove_suffix),
        ("Find", &state.find),
        ("Replace with", &state.replace),
        ("Add prefix", &state.add_prefix),
        ("Add suffix", &state.add_suffix),
    ] {
        if value.contains('/') || value.contains('\\') || value.contains('\0') {
            return Some(format!("{label} cannot contain a path separator."));
        }
    }
    None
}

fn rename_path_key(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = resolved.to_string_lossy().to_string();
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        text.to_lowercase()
    } else {
        text
    }
}

#[derive(Default)]
pub struct DialogState {
    pub ffmpeg_missing: bool,
    pub preset_name: Option<String>,
    pub preset_category: PresetCategory,
    pub confirm_preflight: Option<Preflight>,
    pub confirm_delete_originals: Option<usize>,
    pub rename_preset: Option<(usize, String)>,
    pub review_outputs: Option<Vec<u64>>,
    pub bulk_rename: Option<BulkRenameState>,
    pub about_open: bool,
}

pub struct LelaApp {
    pub files: Vec<FileItem>,
    pub settings: Settings,
    pub presets: Vec<Preset>,
    pub drafts: HashMap<PathBuf, MediaEdits>,
    pub ffmpeg: Option<Arc<Ffmpeg>>,
    pub scan_roots: Vec<PathBuf>,
    pub engine: Option<Engine>,
    pub thumbs: ThumbnailManager,
    pub video_preview: VideoPreview,
    pub app_icon: Option<egui::TextureHandle>,
    pub tab: SettingsTab,
    pub filter: KindFilter,
    pub status_filter: StatusFilter,
    pub search: String,
    pub selected_id: Option<u64>,
    pub selection_anchor: Option<u64>,
    pub list_scroll_x: f32,
    pub sort: SortState,
    pub show_log: bool,
    pub logs: VecDeque<String>,
    pub next_id: u64,
    pub dialogs: DialogState,
    pub toast: Option<(String, Instant)>,
    pub batch_started: Option<Instant>,
    pub batch_total: usize,
    pub batch_ids: HashSet<u64>,
    pub last_save: Instant,
    pub started: Instant,
}

impl LelaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::initialize(&cc.egui_ctx)
    }

    pub fn initialize(egui_ctx: &egui::Context) -> Self {
        let (mut settings, settings_warning) = persist::load_settings();
        settings.clamp();
        let (presets, presets_warning) = persist::load_presets();
        let (drafts, drafts_warning) = persist::load_drafts();
        let ffmpeg = Ffmpeg::detect(settings.ffmpeg_dir.as_deref()).map(Arc::new);

        icons::install(egui_ctx);
        theme::apply(egui_ctx, settings.theme);
        let app_icon = image::load_from_memory(include_bytes!("../assets/icon.png"))
            .ok()
            .map(|image| {
                let rgba = image.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                egui_ctx.load_texture("lela-app-icon", color_image, egui::TextureOptions::LINEAR)
            });

        let mut app = Self {
            files: Vec::new(),
            settings,
            presets,
            drafts,
            ffmpeg,
            scan_roots: Vec::new(),
            engine: None,
            thumbs: ThumbnailManager::new(),
            video_preview: VideoPreview::new(),
            app_icon,
            tab: SettingsTab::Images,
            filter: KindFilter::All,
            status_filter: StatusFilter::All,
            search: String::new(),
            selected_id: None,
            selection_anchor: None,
            list_scroll_x: 0.0,
            sort: SortState::default(),
            show_log: false,
            logs: VecDeque::new(),
            next_id: 1,
            dialogs: DialogState::default(),
            toast: None,
            batch_started: None,
            batch_total: 0,
            batch_ids: HashSet::new(),
            last_save: Instant::now(),
            started: Instant::now(),
        };

        if let Some(warning) = settings_warning {
            app.log(warning);
        }
        if let Some(warning) = presets_warning {
            app.log(warning);
        }
        if let Some(warning) = drafts_warning {
            app.log(warning);
        }
        match app.ffmpeg.clone() {
            Some(ffmpeg) => {
                let summary = ffmpeg.summary();
                log::info!("using {summary}");
                app.log(format!("Using {summary}"));
            }
            None => {
                log::warn!("ffmpeg not found; the setup dialog will be shown");
                app.dialogs.ffmpeg_missing = true;
                app.log("ffmpeg was not found next to the app, in vendor/ffmpeg, or on PATH");
            }
        }

        if let Some(argument) = std::env::args().nth(1) {
            let path = PathBuf::from(argument);
            if path.is_dir() {
                app.load_folder(path);
            } else if path.is_file() {
                app.add_files(vec![path]);
            }
        }

        app
    }

    pub fn log(&mut self, message: impl Into<String>) {
        let stamp = self.started.elapsed().as_secs_f32();
        self.logs
            .push_back(format!("[{stamp:>6.1}s] {}", message.into()));
        while self.logs.len() > 400 {
            self.logs.pop_front();
        }
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now()));
    }

    pub fn is_running(&self) -> bool {
        self.engine.is_some()
    }

    pub fn item(&self, id: u64) -> Option<&FileItem> {
        self.files.iter().find(|item| item.id == id)
    }

    pub fn item_mut(&mut self, id: u64) -> Option<&mut FileItem> {
        self.files.iter_mut().find(|item| item.id == id)
    }

    pub fn pick_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a folder to convert")
            .pick_folder()
        {
            self.load_folder(folder);
        }
    }

    pub fn pick_folders(&mut self) {
        if let Some(folders) = rfd::FileDialog::new()
            .set_title("Add folders")
            .pick_folders()
        {
            self.add_folders(folders);
        }
    }

    pub fn pick_files(&mut self) {
        let extensions: Vec<&str> = scan::IMAGE_EXTENSIONS
            .iter()
            .chain(scan::VIDEO_EXTENSIONS.iter())
            .copied()
            .collect();
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Add images or videos")
            .add_filter("Images and videos", &extensions)
            .pick_files()
        {
            self.add_files(files);
        }
    }

    pub fn load_folder(&mut self, path: PathBuf) {
        let scanned = scan::scan_folder(&path, self.settings.recursive);
        let count = scanned.len();
        self.scan_roots = vec![path.clone()];
        self.files.clear();
        self.selected_id = None;
        self.selection_anchor = None;
        self.list_scroll_x = 0.0;
        self.thumbs.clear();
        let flagged = self.append_scanned(scanned, None);
        self.selected_id = self
            .files
            .iter()
            .find(|file| file.selected)
            .or_else(|| self.files.first())
            .map(|file| file.id);
        self.selection_anchor = self.selected_id;
        if !flagged.is_empty() {
            self.dialogs.review_outputs = Some(flagged);
        }
        self.log(format!(
            "Scanned {} — {count} supported file(s)",
            path.display()
        ));
        if count == 0 {
            self.toast("No supported images or videos found in that folder");
        }
    }

    pub fn add_folders(&mut self, folders: Vec<PathBuf>) {
        if folders.is_empty() {
            return;
        }
        let multiple = !self.files.is_empty() || folders.len() > 1;
        let first_new = self.files.len();
        let mut total = 0;
        let mut flagged = Vec::new();
        for root in &folders {
            let scanned = scan::scan_folder(root, self.settings.recursive);
            total += scanned.len();
            let prefix = if multiple {
                root.file_name().map(PathBuf::from)
            } else {
                None
            };
            flagged.extend(self.append_scanned(scanned, prefix));
            if !self.scan_roots.iter().any(|existing| existing == root) {
                self.scan_roots.push(root.clone());
            }
        }
        if !flagged.is_empty() {
            self.dialogs.review_outputs = Some(flagged);
        }
        if self.selected_id.is_none()
            && let Some(file) = self.files.get(first_new)
        {
            self.selected_id = Some(file.id);
            self.selection_anchor = Some(file.id);
        }
        self.log(format!(
            "Added {} folder(s) — {total} supported file(s)",
            folders.len()
        ));
        if total == 0 {
            self.toast("No supported images or videos found in those folders");
        }
    }

    pub fn add_files(&mut self, files: Vec<PathBuf>) {
        let scanned: Vec<ScannedFile> = files
            .iter()
            .filter_map(|path| scan::scan_one(path))
            .collect();
        if scanned.is_empty() {
            self.toast("Those files aren't a supported image or video type");
            return;
        }
        let first_new = self.files.len();
        let flagged = self.append_scanned(scanned, None);
        if !flagged.is_empty() {
            self.dialogs.review_outputs = Some(flagged);
        }
        if self.selected_id.is_none()
            && let Some(file) = self.files.get(first_new)
        {
            self.selected_id = Some(file.id);
            self.selection_anchor = Some(file.id);
        }
    }

    fn append_scanned(&mut self, scanned: Vec<ScannedFile>, prefix: Option<PathBuf>) -> Vec<u64> {
        let mut flagged = Vec::new();
        let existing: HashSet<PathBuf> = self.files.iter().map(|file| file.path.clone()).collect();
        for mut entry in scanned {
            if existing.contains(&entry.path) {
                continue;
            }
            if let Some(prefix) = &prefix {
                entry.rel = prefix.join(&entry.rel);
            }
            let meta = if entry.kind == MediaKind::Image && entry.meta.width.is_some() {
                Some(entry.meta)
            } else {
                None
            };
            let sort_name = entry
                .path
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let likely_output = util::looks_like_output(
                util::output_settings(&self.settings, entry.kind),
                &entry.path,
                &entry.rel,
            );
            let id = self.next_id;
            let selected = !likely_output;
            self.files.push(FileItem {
                id,
                path: entry.path,
                rel: entry.rel,
                kind: entry.kind,
                sort_name,
                in_size: entry.size,
                meta,
                status: JobStatus::Pending,
                selected,
                marked: false,
                allow_reconvert: false,
                out_path: None,
            });
            self.next_id += 1;
            if likely_output {
                flagged.push(id);
            }
        }
        flagged
    }

    pub fn rescan(&mut self) {
        let roots = self.scan_roots.clone();
        if roots.is_empty() {
            return;
        }
        let focused_path = self
            .selected_id
            .and_then(|id| self.files.iter().find(|file| file.id == id))
            .map(|file| file.path.clone());
        let old: HashMap<PathBuf, (JobStatus, bool, Option<PathBuf>, Option<MediaMeta>)> = self
            .files
            .iter()
            .map(|file| {
                (
                    file.path.clone(),
                    (
                        file.status.clone(),
                        file.selected,
                        file.out_path.clone(),
                        file.meta.clone(),
                    ),
                )
            })
            .collect();

        let multiple = roots.len() > 1;
        let mut scanned = Vec::new();
        for root in &roots {
            let mut files = scan::scan_folder(root, self.settings.recursive);
            if multiple {
                let prefix = root.file_name().map(PathBuf::from);
                if let Some(prefix) = prefix {
                    for entry in &mut files {
                        entry.rel = prefix.join(&entry.rel);
                    }
                }
            }
            scanned.extend(files);
        }

        self.files.clear();
        self.thumbs.clear();
        let mut flagged = Vec::new();
        for entry in scanned {
            let sort_name = entry
                .path
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let likely_output = util::looks_like_output(
                util::output_settings(&self.settings, entry.kind),
                &entry.path,
                &entry.rel,
            );
            let mut item = FileItem {
                id: self.next_id,
                path: entry.path,
                rel: entry.rel,
                kind: entry.kind,
                sort_name,
                in_size: entry.size,
                meta: if entry.kind == MediaKind::Image && entry.meta.width.is_some() {
                    Some(entry.meta)
                } else {
                    None
                },
                status: JobStatus::Pending,
                selected: !likely_output,
                marked: false,
                allow_reconvert: false,
                out_path: None,
            };
            if let Some((status, selected, out_path, meta)) = old.get(&item.path) {
                item.status = status.clone();
                item.selected = *selected;
                item.out_path = out_path.clone();
                if item.meta.is_none() {
                    item.meta = meta.clone();
                }
            }
            if likely_output {
                item.selected = false;
                item.allow_reconvert = false;
                flagged.push(item.id);
            }
            self.files.push(item);
            self.next_id += 1;
        }
        if !flagged.is_empty() {
            self.dialogs.review_outputs = Some(flagged);
        }
        self.selected_id = focused_path
            .and_then(|path| self.files.iter().find(|file| file.path == path))
            .map(|file| file.id);
        self.selection_anchor = self.selected_id;
        self.log(format!("Rescanned {} folder(s)", roots.len()));
    }

    pub fn visible_indices(&self) -> Vec<usize> {
        let needle = self.search.trim().to_lowercase();
        let mut indices: Vec<usize> = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                let matches_kind = self.filter.matches(item.kind);
                let matches_status = self.status_filter.matches(&item.status);
                let matches_search = needle.is_empty()
                    || item.sort_name.contains(&needle)
                    || item.rel_parent_label().to_lowercase().contains(&needle);
                matches_kind && matches_status && matches_search
            })
            .map(|(index, _)| index)
            .collect();

        indices.sort_by(|&a, &b| {
            let ordering = compare_items(&self.files[a], &self.files[b], self.sort.key);
            if self.sort.ascending {
                ordering
            } else {
                ordering.reverse()
            }
        });
        indices
    }

    pub fn set_sort(&mut self, key: SortKey) {
        if self.sort.key == key {
            self.sort.ascending = !self.sort.ascending;
        } else {
            self.sort = SortState {
                key,
                ascending: true,
            };
        }
    }

    pub fn set_all_selected(&mut self, selected: bool) {
        let visible = self.visible_indices();
        for index in visible {
            self.files[index].selected = selected;
        }
    }

    pub fn invert_selection(&mut self) {
        let visible = self.visible_indices();
        for index in visible {
            self.files[index].selected = !self.files[index].selected;
        }
    }

    pub fn toggle_file_selected(&mut self, id: u64) {
        if let Some(file) = self.item_mut(id) {
            file.selected = !file.selected;
            self.selected_id = Some(id);
        }
    }

    pub fn toggle_mark(&mut self, id: u64) {
        if let Some(file) = self.item_mut(id) {
            file.marked = !file.marked;
        }
        self.selected_id = Some(id);
        self.selection_anchor = Some(id);
    }

    pub fn mark_file(&mut self, id: u64, visible: &[usize], shift: bool, toggle: bool) {
        let Some(position) = visible.iter().position(|&index| self.files[index].id == id) else {
            return;
        };
        let clicked = visible[position];
        self.selected_id = Some(id);

        if shift {
            if let Some(anchor) = self.selection_anchor.and_then(|anchor| {
                visible
                    .iter()
                    .position(|&index| self.files[index].id == anchor)
            }) {
                let (start, end) = if anchor <= position {
                    (anchor, position)
                } else {
                    (position, anchor)
                };
                for index in &visible[start..=end] {
                    self.files[*index].marked = true;
                }
            } else {
                self.files[clicked].marked = true;
                self.selection_anchor = Some(id);
            }
            return;
        }

        if toggle {
            self.files[clicked].marked = !self.files[clicked].marked;
            self.selection_anchor = Some(id);
            return;
        }

        for file in &mut self.files {
            file.marked = false;
        }
        self.files[clicked].marked = true;
        self.selection_anchor = Some(id);
    }

    pub fn mark_for_drag(&mut self, id: u64) {
        if let Some(file) = self.item_mut(id) {
            file.marked = true;
            self.selected_id = Some(id);
        }
    }

    pub fn set_all_marked(&mut self, marked: bool) {
        let visible = self.visible_indices();
        for index in visible {
            self.files[index].marked = marked;
        }
    }

    pub fn invert_marks_visible(&mut self) {
        let visible = self.visible_indices();
        for index in visible {
            self.files[index].marked = !self.files[index].marked;
        }
    }

    pub fn merge_marked_into_selection(&mut self) {
        let visible = self.visible_indices();
        let mut merged = 0;
        for index in visible {
            if self.files[index].marked && !self.files[index].selected {
                self.files[index].selected = true;
                merged += 1;
            }
        }
        self.log(format!("Merged {merged} marked file(s) into the selection"));
    }

    pub fn marked_visible_count(&self) -> usize {
        self.visible_indices()
            .into_iter()
            .filter(|&index| self.files[index].marked)
            .count()
    }

    pub fn select_marked_visible(&mut self) {
        let visible = self.visible_indices();
        let marked: HashSet<usize> = visible
            .iter()
            .copied()
            .filter(|&index| self.files[index].marked)
            .collect();
        if marked.is_empty() {
            self.toast("Mark files first");
            return;
        }
        let count = marked.len();
        for index in visible {
            self.files[index].selected = marked.contains(&index);
            self.files[index].marked = false;
        }
        self.log(format!("Selected {count} marked file(s)"));
        self.toast(format!("Selected {count} marked file(s)"));
    }

    pub fn toggle_settings(&mut self) {
        self.settings.settings_open = !self.settings.settings_open;
    }

    pub fn toggle_view(&mut self) {
        self.settings.view_mode = self.settings.view_mode.toggled();
        self.list_scroll_x = 0.0;
    }

    pub fn active_image_preset(&self) -> Option<usize> {
        self.presets.iter().position(|preset| {
            preset.category.includes_images() && preset.images == self.settings.images
        })
    }

    pub fn active_video_preset(&self) -> Option<usize> {
        self.presets.iter().position(|preset| {
            preset.category.includes_videos() && preset.videos == self.settings.videos
        })
    }

    pub fn apply_image_preset(&mut self, index: usize) {
        if let Some(preset) = self.presets.get(index).cloned()
            && preset.category.includes_images()
        {
            self.settings.images = preset.images;
            self.settings.clamp();
            self.log(format!("Applied photo preset {}", preset.name));
        }
    }

    pub fn apply_video_preset(&mut self, index: usize) {
        if let Some(preset) = self.presets.get(index).cloned()
            && preset.category.includes_videos()
        {
            self.settings.videos = preset.videos;
            self.settings.clamp();
            self.log(format!("Applied video preset {}", preset.name));
        }
    }

    pub fn selected_visible_indices(&self) -> Vec<usize> {
        self.visible_indices()
            .into_iter()
            .filter(|&index| self.files[index].selected)
            .collect()
    }

    pub fn selected_visible_count(&self) -> usize {
        self.selected_visible_indices().len()
    }

    pub fn selected_visible_size(&self) -> u64 {
        self.selected_visible_indices()
            .into_iter()
            .map(|index| self.files[index].in_size)
            .sum()
    }

    pub fn selected_indices(&self) -> Vec<usize> {
        self.selected_visible_indices()
            .into_iter()
            .filter(|&index| !self.files[index].status.is_active())
            .collect()
    }

    pub fn clear_list_filters(&mut self) {
        self.filter = KindFilter::All;
        self.status_filter = StatusFilter::All;
    }

    pub fn deletable_originals_count(&self) -> usize {
        self.selected_visible_indices()
            .into_iter()
            .filter(|&index| {
                let file = &self.files[index];
                matches!(file.status, JobStatus::Done { .. }) && file.path.exists()
            })
            .count()
    }

    pub fn request_delete_originals(&mut self) {
        let count = self.deletable_originals_count();
        if count == 0 {
            self.toast("No converted originals selected");
            return;
        }
        self.dialogs.confirm_delete_originals = Some(count);
    }

    pub fn delete_selected_originals(&mut self) {
        let selected: HashSet<usize> = self.selected_visible_indices().into_iter().collect();
        let candidates: Vec<(u64, String, PathBuf, PathBuf, bool)> = self
            .files
            .iter()
            .enumerate()
            .filter(|(index, file)| {
                selected.contains(index)
                    && matches!(file.status, JobStatus::Done { .. })
                    && file.path.exists()
                    && file.out_path.is_some()
            })
            .map(|(_, file)| {
                let output = file.out_path.clone().unwrap_or_default();
                (
                    file.id,
                    file.file_name(),
                    file.path.clone(),
                    output,
                    util::output_settings(&self.settings, file.kind).reuse_original_name,
                )
            })
            .collect();
        let mut removed = Vec::new();
        let mut errors = Vec::new();
        let mut renamed = 0;
        for (_, label, source, output, reuse) in candidates {
            match util::finalize_deleted_original(&source, &output, reuse) {
                Ok(new_output) => {
                    if new_output != output {
                        renamed += 1;
                    }
                    removed.push(source);
                    self.log(format!("Deleted original {label}"));
                }
                Err(error) => errors.push(format!("{label}: {error}")),
            }
        }
        let removed_ids: HashSet<u64> = self
            .files
            .iter()
            .filter(|file| {
                removed
                    .iter()
                    .any(|path| util::paths_equal(path, &file.path))
            })
            .map(|file| file.id)
            .collect();
        let count = removed_ids.len();
        self.files.retain(|file| !removed_ids.contains(&file.id));
        if self.selected_id.is_some_and(|id| removed_ids.contains(&id)) {
            self.selected_id = None;
        }
        if self
            .selection_anchor
            .is_some_and(|id| removed_ids.contains(&id))
        {
            self.selection_anchor = None;
        }
        if count > 0 {
            self.reset_batch_summary();
            self.log(format!(
                "Deleted {count} converted original(s), renamed {renamed} output(s)"
            ));
            self.toast(format!(
                "Deleted {count} original(s), renamed {renamed} output(s)"
            ));
        }
        for error in errors {
            self.log(error);
        }
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats::default();
        for file in &self.files {
            match &file.status {
                JobStatus::Done { out_size } => {
                    stats.done += 1;
                    stats.out_total += out_size;
                    if *out_size < file.in_size {
                        stats.saved += file.in_size - out_size;
                    }
                }
                JobStatus::Failed { .. } => stats.failed += 1,
                JobStatus::Skipped { .. } => stats.skipped += 1,
                JobStatus::Cancelled => stats.cancelled += 1,
                JobStatus::Running { .. } => stats.running += 1,
                JobStatus::Queued => stats.queued += 1,
                JobStatus::Pending => stats.pending += 1,
            }
            if file.selected {
                stats.selected += 1;
                stats.selected_size += file.in_size;
            }
        }
        stats
    }

    pub fn batch_progress(&self) -> f32 {
        if self.batch_ids.is_empty() {
            return 0.0;
        }
        let sum: f32 = self
            .files
            .iter()
            .filter(|file| self.batch_ids.contains(&file.id))
            .map(|file| file.status.fraction())
            .sum();
        (sum / self.batch_ids.len() as f32).clamp(0.0, 1.0)
    }

    pub fn planned_out_path(&self, item: &FileItem) -> PathBuf {
        util::derive_output_path(&item.path, &item.rel, item.kind, &self.settings)
    }

    pub fn start_batch(&mut self) {
        self.begin_batch(false);
    }

    pub fn begin_batch(&mut self, confirmed: bool) {
        if self.is_running() {
            return;
        }
        let Some(ffmpeg) = self.ffmpeg.clone() else {
            self.dialogs.ffmpeg_missing = true;
            return;
        };
        self.settings.clamp();

        let selected = self.selected_indices();
        if selected.is_empty() {
            self.toast("Select at least one file to convert");
            return;
        }

        let needs_probe =
            self.settings.images.min_long_edge > 0 || self.settings.videos.min_duration_s > 0;
        if needs_probe {
            for &index in &selected {
                let needs_this = {
                    let item = &self.files[index];
                    match item.kind {
                        MediaKind::Image => {
                            self.settings.images.min_long_edge > 0
                                && item
                                    .meta
                                    .as_ref()
                                    .and_then(|meta| match (meta.width, meta.height) {
                                        (Some(width), Some(height)) => Some(width.max(height)),
                                        _ => None,
                                    })
                                    .is_none()
                        }
                        MediaKind::Video => {
                            self.settings.videos.min_duration_s > 0
                                && item
                                    .meta
                                    .as_ref()
                                    .and_then(|meta| meta.duration_s)
                                    .is_none()
                        }
                    }
                };
                if needs_this {
                    let (path, kind) = {
                        let item = &self.files[index];
                        (item.path.clone(), item.kind)
                    };
                    let meta = probe::probe(&ffmpeg, &path, kind);
                    self.files[index].meta = Some(meta);
                }
            }
        }

        let mut active = Vec::with_capacity(selected.len());
        let mut skipped_small = 0;
        for index in selected {
            let skip_reason = {
                let item = &self.files[index];
                if self.looks_like_output(item) && !item.allow_reconvert {
                    Some(
                        "Looks like an existing converted output; change output naming or explicitly allow it"
                            .to_string(),
                    )
                } else {
                    match item.kind {
                        MediaKind::Image => self
                            .settings
                            .images
                            .ignore_reason(item.in_size, item.meta.as_ref()),
                        MediaKind::Video => self
                            .settings
                            .videos
                            .ignore_reason(item.in_size, item.meta.as_ref()),
                    }
                }
            };
            if let Some(reason) = skip_reason {
                self.files[index].status = JobStatus::Skipped { reason };
                self.files[index].out_path = None;
                skipped_small += 1;
            } else {
                active.push(index);
            }
        }
        if skipped_small > 0 {
            self.log(format!(
                "Skipped {skipped_small} file(s) that were below limits or looked like existing outputs"
            ));
        }
        if active.is_empty() {
            self.reset_batch_summary();
            self.toast("All selected files were skipped (limits or output-looking names)");
            return;
        }
        let selected = active;

        let delete_originals = selected
            .iter()
            .filter(|&&index| {
                let file = &self.files[index];
                util::output_settings(&self.settings, file.kind).delete_original
                    && file.path.exists()
            })
            .count();
        let overwrite_outputs = selected
            .iter()
            .filter(|&&index| {
                let file = &self.files[index];
                util::output_settings(&self.settings, file.kind).on_exists == Exists::Overwrite
                    && self.planned_out_path(file).exists()
            })
            .count();
        let reuse_names = selected
            .iter()
            .filter(|&&index| {
                let file = &self.files[index];
                let output = util::output_settings(&self.settings, file.kind);
                output.delete_original && output.reuse_original_name && file.path.exists()
            })
            .count();
        if !confirmed && (delete_originals > 0 || overwrite_outputs > 0) {
            self.dialogs.confirm_preflight = Some(Preflight {
                delete_originals,
                overwrite_outputs,
                reuse_names,
            });
            return;
        }

        let passlog_dir = std::env::temp_dir()
            .join("lela-file-convertor")
            .join("passlog");
        let _ = std::fs::create_dir_all(&passlog_dir);

        let mut jobs = Vec::with_capacity(selected.len());
        let mut queued = Vec::with_capacity(selected.len());
        for index in selected {
            let item = &self.files[index];
            let final_out = self.planned_out_path(item);
            let temp_out = util::temp_path(&final_out);
            let (spec, keep_smaller) = match item.kind {
                MediaKind::Image => (
                    EncodeSpec::Image(self.settings.images.clone()),
                    self.settings.images.keep_only_if_smaller,
                ),
                MediaKind::Video => (
                    EncodeSpec::Video(self.settings.videos.clone()),
                    self.settings.videos.keep_only_if_smaller,
                ),
            };
            jobs.push(Job {
                id: item.id,
                input: item.path.clone(),
                edits: self
                    .drafts
                    .get(&item.path)
                    .cloned()
                    .unwrap_or_default()
                    .normalized(),
                temp_out,
                final_out: final_out.clone(),
                kind: item.kind,
                spec,
                passlog_dir: passlog_dir.clone(),
                on_exists: util::output_settings(&self.settings, item.kind).on_exists,
                keep_only_if_smaller: keep_smaller,
                preserve_timestamps: util::output_settings(&self.settings, item.kind)
                    .preserve_timestamps,
            });
            queued.push((index, item.id, final_out));
        }

        for (index, _, out_path) in &queued {
            self.files[*index].status = JobStatus::Queued;
            self.files[*index].out_path = Some(out_path.clone());
        }

        let total = jobs.len();
        self.batch_ids = queued.iter().map(|(_, id, _)| *id).collect();
        self.batch_total = total;
        self.batch_started = Some(Instant::now());
        self.engine = Some(Engine::start(
            ffmpeg,
            jobs,
            self.settings.image_workers,
            self.settings.video_workers,
        ));
        self.log(format!(
            "Started {total} job(s) — {} image worker(s), {} video worker(s)",
            self.settings.image_workers, self.settings.video_workers
        ));
    }

    pub fn cancel_batch(&mut self) {
        if let Some(engine) = self.engine.take() {
            engine.cancel();
        }
        let mut cancelled = 0;
        for file in &mut self.files {
            if file.status.is_active() {
                file.status = JobStatus::Cancelled;
                cancelled += 1;
            }
        }
        self.log(format!("Cancelled {cancelled} job(s)"));
        self.toast("Conversion cancelled");
    }

    pub fn drain_engine(&mut self) {
        let events = match &self.engine {
            Some(engine) => engine.poll(),
            None => return,
        };

        let mut batch_done: Option<u128> = None;
        for event in events {
            match event {
                EngineEvent::Started { id, pass_count } => {
                    if let Some(item) = self.item_mut(id) {
                        item.status = JobStatus::Running {
                            progress: 0.0,
                            speed: None,
                            pass: 1,
                        };
                    }
                    self.log(format!("Job {id} started ({pass_count} pass)"));
                }
                EngineEvent::Progress {
                    id,
                    fraction,
                    speed,
                    pass,
                } => {
                    if let Some(item) = self.item_mut(id)
                        && matches!(item.status, JobStatus::Running { .. } | JobStatus::Queued)
                    {
                        item.status = JobStatus::Running {
                            progress: fraction,
                            speed,
                            pass,
                        };
                    }
                }
                EngineEvent::Finished {
                    id,
                    out_path,
                    out_size,
                    elapsed_ms,
                } => {
                    let mut label = format!("job {id}");
                    let delete_original = self.item(id).map(|item| {
                        let output = util::output_settings(&self.settings, item.kind);
                        (
                            item.path.clone(),
                            output.delete_original,
                            output.reuse_original_name,
                        )
                    });
                    if let Some(item) = self.item_mut(id) {
                        label = item.file_name();
                        item.status = JobStatus::Done { out_size };
                        item.out_path = Some(out_path.clone());
                    }
                    if let Some((source, true, reuse)) = delete_original {
                        match util::finalize_deleted_original(&source, &out_path, reuse) {
                            Ok(new_path) => {
                                if new_path != out_path {
                                    if let Some(item) = self.item_mut(id) {
                                        item.out_path = Some(new_path.clone());
                                    }
                                    self.log(format!(
                                        "Renamed output for {label} to the original name"
                                    ));
                                }
                                self.log(format!("Deleted original {label}"));
                            }
                            Err(error) => {
                                self.log(format!("Could not finalize original {label}: {error}"))
                            }
                        }
                    }
                    self.log(format!(
                        "Finished {label} → {} ({:.1}s)",
                        util::format_bytes(out_size),
                        elapsed_ms as f64 / 1000.0
                    ));
                }
                EngineEvent::Skipped { id, reason } => {
                    let mut label = format!("job {id}");
                    if let Some(item) = self.item_mut(id) {
                        label = item.file_name();
                        item.status = JobStatus::Skipped {
                            reason: reason.clone(),
                        };
                    }
                    self.log(format!("Skipped {label}: {reason}"));
                }
                EngineEvent::Failed { id, error } => {
                    let mut label = format!("job {id}");
                    if let Some(item) = self.item_mut(id) {
                        label = item.file_name();
                        item.status = JobStatus::Failed {
                            error: error.clone(),
                        };
                    }
                    self.log(format!("Failed {label}: {error}"));
                }
                EngineEvent::BatchDone { elapsed_ms } => {
                    batch_done = Some(elapsed_ms);
                }
            }
        }

        if let Some(elapsed_ms) = batch_done {
            self.engine = None;
            let stats = self.stats();
            self.log(format!(
                "Batch finished in {:.1}s — {} done, {} skipped, {} failed ({} saved)",
                elapsed_ms as f64 / 1000.0,
                stats.done,
                stats.skipped,
                stats.failed,
                util::format_bytes(stats.saved)
            ));
            self.toast("Batch finished");
        }
    }

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.settings.theme = self.settings.theme.toggled();
        theme::apply(ctx, self.settings.theme);
        self.log(format!("Theme: {}", self.settings.theme.label()));
    }

    pub fn remove_selected(&mut self) {
        if self.is_running() {
            self.toast("Cancel the batch before removing files");
            return;
        }
        let ids: HashSet<u64> = self
            .selected_visible_indices()
            .into_iter()
            .map(|index| self.files[index].id)
            .collect();
        if ids.is_empty() {
            self.toast("Select files to remove");
            return;
        }
        let count = ids.len();
        self.files.retain(|file| !ids.contains(&file.id));
        if let Some(selected) = self.selected_id
            && ids.contains(&selected)
        {
            self.selected_id = None;
        }
        if let Some(anchor) = self.selection_anchor
            && ids.contains(&anchor)
        {
            self.selection_anchor = None;
        }
        self.reset_batch_summary();
        self.log(format!("Removed {count} file(s) from the list"));
        self.toast(format!("Removed {count} file(s)"));
    }

    pub fn remove_file(&mut self, id: u64) {
        if self.is_running() {
            self.toast("Cancel the batch before removing files");
            return;
        }
        self.files.retain(|file| file.id != id);
        if self.selected_id == Some(id) {
            self.selected_id = None;
        }
        if self.selection_anchor == Some(id) {
            self.selection_anchor = None;
        }
        self.reset_batch_summary();
    }

    pub fn looks_like_output(&self, file: &FileItem) -> bool {
        util::looks_like_output(
            util::output_settings(&self.settings, file.kind),
            &file.path,
            &file.rel,
        )
    }

    pub fn request_bulk_rename(&mut self) {
        if self.is_running() {
            self.toast("Cancel the batch before renaming files");
            return;
        }
        let selected = self.selected_visible_indices();
        if selected.is_empty() {
            self.toast("Select files to rename");
            return;
        }
        let mut prefixes = HashSet::new();
        let mut suffixes = HashSet::new();
        for index in selected {
            let file = &self.files[index];
            let output = util::output_settings(&self.settings, file.kind);
            prefixes.insert(util::sanitize_suffix(&output.prefix));
            suffixes.insert(util::sanitize_suffix(&output.suffix));
        }
        let common = |values: HashSet<String>| {
            if values.len() == 1 {
                values.into_iter().next().unwrap_or_default()
            } else {
                String::new()
            }
        };
        self.dialogs.bulk_rename = Some(BulkRenameState::new(common(prefixes), common(suffixes)));
    }

    pub fn bulk_rename_plan(&self, state: &BulkRenameState) -> BulkRenamePlan {
        let mut plan = BulkRenamePlan::default();
        let selected = self.selected_visible_indices();
        if selected.is_empty() {
            plan.field_error = Some("Select at least one file to rename.".to_string());
            return plan;
        }
        if let Some(error) = validate_rename_fields(state) {
            plan.field_error = Some(error);
            return plan;
        }

        for index in selected {
            let file = &self.files[index];
            let (source, is_output, missing) = match &file.out_path {
                Some(output) => (
                    output.clone(),
                    true,
                    (!output.exists()).then(|| "Converted output is missing.".to_string()),
                ),
                None => (
                    file.path.clone(),
                    false,
                    (!file.path.exists()).then(|| "File is missing.".to_string()),
                ),
            };
            let current_name = source
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| source.display().to_string());
            if let Some(issue) = missing {
                plan.rows.push(BulkRenameRow {
                    id: file.id,
                    source,
                    target: None,
                    is_output,
                    current_name: current_name.clone(),
                    new_name: current_name,
                    changed: false,
                    issue: Some(issue),
                });
                continue;
            }
            let Some(mut stem) = source
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
            else {
                plan.rows.push(BulkRenameRow {
                    id: file.id,
                    source,
                    target: None,
                    is_output,
                    current_name: current_name.clone(),
                    new_name: current_name,
                    changed: false,
                    issue: Some("Could not read the file name.".to_string()),
                });
                continue;
            };
            let extension = source
                .extension()
                .map(|ext| ext.to_string_lossy().to_string());

            if !state.remove_prefix.is_empty()
                && let Some(stripped) = stem.strip_prefix(&state.remove_prefix)
            {
                stem = stripped.to_string();
            }
            if !state.remove_suffix.is_empty()
                && let Some(stripped) = stem.strip_suffix(&state.remove_suffix)
            {
                stem = stripped.to_string();
            }
            if !state.find.is_empty() {
                stem = stem.replace(&state.find, &state.replace);
            }
            if !state.add_prefix.is_empty() {
                stem = format!("{}{stem}", state.add_prefix);
            }
            if !state.add_suffix.is_empty() {
                stem = format!("{stem}{}", state.add_suffix);
            }
            let new_name = match &extension {
                Some(ext) => format!("{stem}.{ext}"),
                None => stem.clone(),
            };
            if new_name == current_name {
                plan.unchanged += 1;
                continue;
            }
            if stem.is_empty() || stem == "." || stem == ".." {
                plan.rows.push(BulkRenameRow {
                    id: file.id,
                    source,
                    target: None,
                    is_output,
                    current_name,
                    new_name,
                    changed: false,
                    issue: Some("The new name would be empty.".to_string()),
                });
                continue;
            }
            if stem.contains('/') || stem.contains('\\') || stem.contains('\0') {
                plan.rows.push(BulkRenameRow {
                    id: file.id,
                    source,
                    target: None,
                    is_output,
                    current_name,
                    new_name,
                    changed: false,
                    issue: Some("The new name contains a path separator.".to_string()),
                });
                continue;
            }
            let target = source.with_file_name(&new_name);
            plan.rows.push(BulkRenameRow {
                id: file.id,
                source,
                target: Some(target),
                is_output,
                current_name,
                new_name,
                changed: true,
                issue: None,
            });
        }

        let mut target_counts: HashMap<String, usize> = HashMap::new();
        for row in &plan.rows {
            if let Some(target) = &row.target {
                *target_counts.entry(rename_path_key(target)).or_default() += 1;
            }
        }
        for row in &mut plan.rows {
            let Some(target) = &row.target else {
                continue;
            };
            if row.issue.is_some() {
                continue;
            }
            if target_counts
                .get(&rename_path_key(target))
                .is_some_and(|count| *count > 1)
            {
                row.issue = Some("Another selected file would get this name.".to_string());
                continue;
            }
            if target.exists() && !util::paths_equal(&row.source, target) {
                row.issue = Some(
                    "A file with this name already exists. Nothing is overwritten.".to_string(),
                );
            }
        }
        plan
    }

    pub fn apply_bulk_rename(&mut self, state: &BulkRenameState) {
        let plan = self.bulk_rename_plan(state);
        if !plan.can_apply() {
            self.toast("Fix rename problems before applying");
            return;
        }
        let rows: Vec<BulkRenameRow> = plan
            .rows
            .into_iter()
            .filter(|row| row.changed && row.target.is_some() && row.issue.is_none())
            .collect();
        let mut staged: Vec<(BulkRenameRow, PathBuf)> = Vec::new();
        for row in rows {
            let temp = util::unique_path(&row.source.with_file_name(format!(
                ".lela-rename-{}-{}",
                std::process::id(),
                row.id
            )));
            match std::fs::rename(&row.source, &temp) {
                Ok(()) => staged.push((row, temp)),
                Err(error) => {
                    self.log(format!(
                        "Could not stage rename for {}: {error}",
                        row.source.display()
                    ));
                    for (staged_row, staged_path) in staged {
                        let _ = std::fs::rename(staged_path, staged_row.source);
                    }
                    self.toast("Rename failed while staging files; nothing changed");
                    return;
                }
            }
        }

        let mut renamed = 0;
        let mut failed = 0;
        for (row, temp) in staged {
            let Some(target) = row.target.clone() else {
                let _ = std::fs::rename(&temp, &row.source);
                failed += 1;
                continue;
            };
            if target.exists() {
                let _ = std::fs::rename(&temp, &row.source);
                self.log(format!(
                    "Skipped rename because {} appeared while renaming",
                    target.display()
                ));
                failed += 1;
                continue;
            }
            match std::fs::rename(&temp, &target) {
                Ok(()) => {
                    if row.is_output {
                        self.rename_output_item(row.id, &target);
                    } else {
                        self.rename_file_item(&row.source, &target);
                    }
                    renamed += 1;
                    self.log(format!("Renamed {} → {}", row.current_name, row.new_name));
                }
                Err(error) => {
                    let _ = std::fs::rename(&temp, &row.source);
                    self.log(format!("Could not rename {}: {error}", row.current_name));
                    failed += 1;
                }
            }
        }
        self.dialogs.bulk_rename = None;
        if renamed == 0 {
            self.toast("No files were renamed");
        } else if failed > 0 {
            self.toast(format!("Renamed {renamed} file(s); {failed} failed"));
        } else {
            self.toast(format!("Renamed {renamed} file(s)"));
        }
    }

    fn rename_output_item(&mut self, id: u64, new: &Path) {
        if let Some(file) = self.files.iter_mut().find(|file| file.id == id) {
            file.out_path = Some(new.to_path_buf());
            if !file.path.exists() {
                file.sort_name = new
                    .file_name()
                    .map(|name| name.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
            }
        }
    }

    fn rename_file_item(&mut self, old: &Path, new: &Path) {
        let draft = self.drafts.remove(old);
        if let Some(file) = self
            .files
            .iter_mut()
            .find(|file| util::paths_equal(&file.path, old))
        {
            file.path = new.to_path_buf();
            file.rel = file.rel.with_file_name(
                new.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            file.sort_name = new
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
        }
        if let Some(draft) = draft {
            self.drafts.insert(new.to_path_buf(), draft);
        }
    }

    pub fn has_active_filters(&self) -> bool {
        !self.search.trim().is_empty()
            || self.filter != KindFilter::All
            || self.status_filter != StatusFilter::All
    }

    pub fn clear_files(&mut self) {
        if self.is_running() {
            self.toast("Cancel the batch before clearing the list");
            return;
        }
        let visible = self.visible_indices();
        if visible.is_empty() {
            return;
        }
        let clearing_all = visible.len() == self.files.len();
        let ids: HashSet<u64> = visible
            .into_iter()
            .map(|index| self.files[index].id)
            .collect();
        let count = ids.len();
        self.files.retain(|file| !ids.contains(&file.id));
        if self.selected_id.is_some_and(|id| ids.contains(&id)) {
            self.selected_id = None;
        }
        if self.selection_anchor.is_some_and(|id| ids.contains(&id)) {
            self.selection_anchor = None;
        }
        if clearing_all {
            self.scan_roots.clear();
        }
        self.thumbs.clear();
        self.reset_batch_summary();
        self.log(format!("Cleared {count} file(s)"));
        self.toast(if clearing_all {
            "List cleared".to_string()
        } else {
            format!("Cleared {count} filtered file(s)")
        });
    }

    fn reset_batch_summary(&mut self) {
        self.batch_ids.clear();
        self.batch_total = 0;
        self.batch_started = None;
    }

    pub fn included_count(&self) -> usize {
        self.selected_visible_count()
    }

    fn sync_video_preview(&mut self) {
        let video = self
            .selected_id
            .and_then(|id| self.files.iter().find(|file| file.id == id))
            .filter(|file| file.kind == MediaKind::Video)
            .map(|file| (file.id, file.path.clone()));
        let ffmpeg = self.ffmpeg.clone();
        if self.settings.show_details
            && let Some((id, path)) = video
        {
            let edits = self.draft_for(&path);
            let start = edits.video.trim_start_s.unwrap_or(0.0);
            let window = edits
                .video
                .trim_end_s
                .map(|end| (end - start).clamp(0.1, 6.0))
                .unwrap_or(6.0);
            self.video_preview.ensure(id, &path, start, window, ffmpeg);
        } else {
            self.video_preview.clear();
        }
    }

    pub fn apply_preset(&mut self, index: usize) {
        if let Some(preset) = self.presets.get(index).cloned() {
            match preset.category {
                PresetCategory::Images => self.settings.images = preset.images,
                PresetCategory::Videos => self.settings.videos = preset.videos,
                PresetCategory::Both => {
                    self.settings.images = preset.images;
                    self.settings.videos = preset.videos;
                }
            }
            self.settings.clamp();
            self.log(format!("Applied preset “{}”", preset.name));
            self.toast(format!("Applied “{}”", preset.name));
        }
    }

    pub fn draft_for(&self, path: &Path) -> MediaEdits {
        self.drafts
            .get(path)
            .cloned()
            .unwrap_or_default()
            .normalized()
    }

    pub fn draft_mut(&mut self, path: &Path) -> &mut MediaEdits {
        self.drafts.entry(path.to_path_buf()).or_default()
    }

    pub fn has_edits(&self, path: &Path) -> bool {
        self.drafts.get(path).is_some_and(MediaEdits::is_edited)
    }

    pub fn reset_edits(&mut self, path: &Path) {
        self.drafts.remove(path);
        let _ = persist::save_drafts(&self.drafts);
    }

    pub fn save_edits(&mut self, path: &Path) {
        if let Some(edits) = self.drafts.get_mut(path) {
            *edits = edits.normalized();
            if !edits.is_edited() {
                self.drafts.remove(path);
            }
        }
        match persist::save_drafts(&self.drafts) {
            Ok(()) => {
                self.log("Saved edit drafts");
                self.toast("Edits saved");
            }
            Err(error) => self.log(error),
        }
    }

    pub fn save_preset(&mut self, name: &str, category: PresetCategory) {
        let name = name.trim();
        if name.is_empty() {
            self.toast("Give the preset a name first");
            return;
        }
        let images = if category.includes_images() {
            self.settings.images.clone()
        } else {
            crate::core::model::ImageSettings::default()
        };
        let videos = if category.includes_videos() {
            self.settings.videos.clone()
        } else {
            crate::core::model::VideoSettings::default()
        };
        self.presets.push(Preset {
            name: name.to_string(),
            category,
            images,
            videos,
        });
        if let Err(error) = persist::save_presets(&self.presets) {
            self.log(error);
        }
        self.log(format!("Saved preset “{name}”"));
        self.toast("Preset saved");
    }

    pub fn delete_preset(&mut self, index: usize) {
        if index < self.presets.len() {
            let removed = self.presets.remove(index);
            let _ = persist::save_presets(&self.presets);
            self.log(format!("Deleted preset “{}”", removed.name));
        }
    }

    pub fn reset_presets(&mut self) {
        let mut added = 0;
        for builtin in presets::builtins() {
            if !self
                .presets
                .iter()
                .any(|preset| preset.name == builtin.name)
            {
                self.presets.push(builtin);
                added += 1;
            }
        }
        let _ = persist::save_presets(&self.presets);
        self.log(format!("Restored {added} built-in preset(s)"));
        self.toast(if added == 0 {
            "Built-in presets are already present".to_string()
        } else {
            format!("Restored {added} built-in preset(s)")
        });
    }

    pub fn rename_preset(&mut self, index: usize, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            self.toast("Give the preset a name first");
            return;
        }
        if let Some(preset) = self.presets.get_mut(index) {
            preset.name = name.to_string();
            let _ = persist::save_presets(&self.presets);
            self.log(format!("Renamed preset to “{name}”"));
            self.toast("Preset renamed");
        }
    }

    pub fn open_about(&mut self) {
        self.dialogs.about_open = true;
    }

    pub fn open_output_folder(&mut self) {
        let file = self
            .selected_id
            .and_then(|id| self.files.iter().find(|file| file.id == id))
            .or_else(|| self.files.iter().find(|file| file.selected))
            .or_else(|| self.files.first());
        let folder = file.and_then(|file| {
            self.planned_out_path(file)
                .parent()
                .map(Path::to_path_buf)
                .filter(|path| path.is_dir())
                .or_else(|| {
                    util::output_settings(&self.settings, file.kind)
                        .custom_dir
                        .clone()
                        .filter(|path| path.is_dir())
                })
                .or_else(|| file.path.parent().map(Path::to_path_buf))
        });

        match folder {
            Some(folder) if util::open_folder(&folder) => {}
            _ => self.toast("No output folder to open yet"),
        }
    }

    pub fn locate_ffmpeg(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Select the ffmpeg executable")
            .pick_file()
        {
            self.settings.ffmpeg_dir = path.parent().map(Path::to_path_buf);
            self.refresh_ffmpeg();
        }
    }

    pub fn refresh_ffmpeg(&mut self) {
        self.ffmpeg = Ffmpeg::detect(self.settings.ffmpeg_dir.as_deref()).map(Arc::new);
        if let Some(ffmpeg) = self.ffmpeg.clone() {
            self.dialogs.ffmpeg_missing = false;
            self.log(format!("Using {}", ffmpeg.summary()));
            self.toast("ffmpeg ready");
        } else {
            self.dialogs.ffmpeg_missing = true;
            self.log("ffmpeg still could not be found");
            self.toast("ffmpeg still not found");
        }
    }

    fn maybe_save(&mut self) {
        if self.last_save.elapsed() >= Duration::from_secs(4) {
            let _ = persist::save_settings(&self.settings);
            let _ = persist::save_presets(&self.presets);
            let _ = persist::save_drafts(&self.drafts);
            self.last_save = Instant::now();
        }
    }

    fn handle_dropped(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let mut directories = Vec::new();
        let mut files = Vec::new();
        for file in dropped {
            let path = file.path().to_path_buf();
            if path.is_dir() {
                directories.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }

        if !directories.is_empty() {
            if self.files.is_empty() && directories.len() == 1 {
                self.load_folder(directories.remove(0));
            } else {
                self.add_folders(directories);
            }
        }
        if !files.is_empty() {
            self.add_files(files);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let dialog_open = self.dialogs.ffmpeg_missing
            || self.dialogs.preset_name.is_some()
            || self.dialogs.confirm_preflight.is_some()
            || self.dialogs.confirm_delete_originals.is_some()
            || self.dialogs.rename_preset.is_some()
            || self.dialogs.review_outputs.is_some()
            || self.dialogs.bulk_rename.is_some()
            || self.dialogs.about_open;

        let open = ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::O));
        if open {
            self.pick_folder();
        }

        let start =
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        if start && !dialog_open && !self.is_running() {
            self.start_batch();
        }

        let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if escape && !dialog_open && self.is_running() {
            self.cancel_batch();
        }

        if !dialog_open && ctx.memory(|memory| memory.focused().is_none()) {
            let delete = ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            });
            if delete {
                self.remove_selected();
            }

            let select_all =
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
            if select_all {
                self.set_all_selected(true);
            }
        }
    }
    fn shutdown(&mut self) {
        self.video_preview.clear();
        if let Some(mut engine) = self.engine.take() {
            engine.shutdown();
        }
        let _ = persist::save_settings(&self.settings);
        let _ = persist::save_presets(&self.presets);
        let _ = persist::save_drafts(&self.drafts);
    }
}

fn compare_items(a: &FileItem, b: &FileItem, key: SortKey) -> std::cmp::Ordering {
    match key {
        SortKey::Name => a
            .file_name()
            .to_lowercase()
            .cmp(&b.file_name().to_lowercase()),
        SortKey::Kind => a
            .kind
            .label()
            .cmp(b.kind.label())
            .then_with(|| a.path.cmp(&b.path)),
        SortKey::Size => a.in_size.cmp(&b.in_size).then_with(|| a.path.cmp(&b.path)),
        SortKey::Status => status_rank(&a.status)
            .cmp(&status_rank(&b.status))
            .then_with(|| a.path.cmp(&b.path)),
    }
}

fn status_rank(status: &JobStatus) -> u8 {
    match status {
        JobStatus::Failed { .. } => 0,
        JobStatus::Running { .. } => 1,
        JobStatus::Queued => 2,
        JobStatus::Pending => 3,
        JobStatus::Skipped { .. } => 4,
        JobStatus::Done { .. } => 5,
        JobStatus::Cancelled => 6,
    }
}

impl eframe::App for LelaApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_dropped(ctx);
        self.handle_shortcuts(ctx);
        self.drain_engine();
        self.sync_video_preview();
        self.video_preview.poll(ctx);
        if let Some((id, path, kind)) = self.selected_id.and_then(|id| {
            self.files
                .iter()
                .find(|file| file.id == id)
                .map(|file| (id, file.path.clone(), file.kind))
        }) {
            self.thumbs.request(id, &path, kind, self.ffmpeg.clone());
        }
        for (id, meta) in self.thumbs.poll(ctx) {
            if let Some(item) = self.item_mut(id)
                && item.meta.is_none()
            {
                item.meta = Some(meta);
            }
        }
        if self.thumbs.is_busy() || self.video_preview.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        self.maybe_save();

        let toast_expired = self
            .toast
            .as_ref()
            .map(|(_, shown_at)| shown_at.elapsed() > Duration::from_secs(4))
            .unwrap_or(false);
        if toast_expired {
            self.toast = None;
        }

        if self.is_running() || self.thumbs.is_busy() || self.video_preview.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = theme::Palette::get(&ctx);

        egui::Panel::top("title_bar")
            .exact_size(theme::TITLEBAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(palette.surface)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| title_bar::show(self, ui));

        egui::Panel::top("toolbar")
            .exact_size(theme::TOOLBAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(palette.surface)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| toolbar::show(self, ui));

        egui::Panel::bottom("batch_bar")
            .exact_size(theme::BATCHBAR_HEIGHT)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| batch_bar::show(self, ui));

        if self.show_log {
            egui::Panel::bottom("log_panel")
                .resizable(true)
                .default_size(170.0)
                .min_size(96.0)
                .max_size(380.0)
                .frame(
                    egui::Frame::NONE
                        .fill(palette.surface)
                        .inner_margin(egui::Margin::symmetric(16, 8)),
                )
                .show(ui, |ui| batch_bar::log_panel(self, ui));
        }

        if self.settings.settings_open {
            let response = egui::Panel::left("settings_panel")
                .resizable(true)
                .default_size(self.settings.settings_width)
                .min_size(260.0)
                .max_size(520.0)
                .frame(
                    egui::Frame::NONE
                        .fill(palette.surface)
                        .inner_margin(egui::Margin::symmetric(12, 0)),
                )
                .show(ui, |ui| settings_panel::show(self, ui));
            self.settings.settings_width = response.response.rect.width().clamp(260.0, 520.0);
        }

        if self.settings.show_details {
            egui::Panel::right("inspector_panel")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(self.settings.inspector_width)
                .frame(egui::Frame::NONE.fill(palette.surface))
                .show(ui, |ui| inspector::show(self, ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(12, 4))
                    .show(ui, |ui| {
                        selection_bar::show(self, ui);
                        file_list::show(self, ui);
                    });
            });

        dialogs::show(self, &ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::Palette::for_mode(self.settings.theme)
            .bg
            .to_normalized_gamma_f32()
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        let _ = persist::save_settings(&self.settings);
        let _ = persist::save_presets(&self.presets);
    }

    #[cfg(feature = "screenshot")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }

    #[cfg(not(feature = "screenshot"))]
    fn on_exit(&mut self) {
        self.shutdown();
    }
}
