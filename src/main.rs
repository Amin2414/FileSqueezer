//! FileSqueezer - shrink Office and PDF files under a size limit by
//! recompressing the pictures already inside them. The original file is never
//! modified; a new `<stem>_1.<ext>` copy is written next to it.

#![windows_subsystem = "windows"]

mod squeeze;
mod update;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;

enum Msg {
    ItemStarted(usize),
    Progress { fraction: f32, label: String },
    ItemDone(usize, Result<squeeze::Report, String>),
    AllDone { cancelled: bool },
    UpdateChecked(Result<Option<update::Release>, String>),
    UpdateReady(Result<PathBuf, String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemState {
    Pending,
    Running,
    Done,
    Failed,
}

struct QueueItem {
    path: PathBuf,
    state: ItemState,
    report: Option<squeeze::Report>,
    error: Option<String>,
    progress: f32,
    progress_label: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
enum Theme {
    #[serde(rename = "light")]
    Light,
    #[serde(rename = "dark")]
    Dark,
    #[serde(rename = "midnight")]
    Midnight,
}

impl Default for Theme {
    fn default() -> Self {
        Self::Light
    }
}

impl Theme {
    const ALL: [Theme; 3] = [Theme::Light, Theme::Dark, Theme::Midnight];

    fn label(self) -> &'static str {
        match self {
            Theme::Light => "İşıqlı",
            Theme::Dark => "Qaranlıq",
            Theme::Midnight => "Gecə yarısı",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Theme::Light => "Açıq, gündüz üçün standart görünüş.",
            Theme::Dark => "Tünd boz-qara görünüş.",
            Theme::Midnight => "Dərin tünd göy-qara gecə yarısı mövzusu.",
        }
    }

    fn palette(self) -> Palette {
        match self {
            Theme::Light => Palette {
                bg: egui::Color32::from_rgb(243, 246, 250),
                card_fill: egui::Color32::WHITE,
                card_border: egui::Color32::from_rgb(214, 220, 228),
                item_fill: egui::Color32::from_rgb(248, 250, 252),
                item_border: egui::Color32::from_rgb(224, 229, 235),
                title: egui::Color32::from_rgb(24, 34, 48),
                update_link: egui::Color32::from_rgb(20, 90, 150),
                success: egui::Color32::from_rgb(0, 130, 78),
                warning: egui::Color32::from_rgb(190, 90, 0),
                error: egui::Color32::from_rgb(190, 60, 50),
                running: egui::Color32::from_rgb(20, 90, 160),
                primary_fill: egui::Color32::from_rgb(0, 125, 82),
                danger_fill: egui::Color32::from_rgb(190, 60, 50),
                text: egui::Color32::from_rgb(30, 38, 50),
                weak_text: egui::Color32::from_rgb(110, 120, 135),
                input_bg: egui::Color32::WHITE,
                widget_fill: egui::Color32::from_rgb(234, 238, 244),
                widget_hover: egui::Color32::from_rgb(222, 229, 238),
                widget_active: egui::Color32::from_rgb(206, 216, 230),
                widget_border: egui::Color32::from_rgb(190, 199, 212),
                selection: egui::Color32::from_rgb(180, 208, 240),
            },
            Theme::Dark => Palette {
                bg: egui::Color32::from_rgb(24, 26, 30),
                card_fill: egui::Color32::from_rgb(34, 37, 43),
                card_border: egui::Color32::from_rgb(62, 67, 76),
                item_fill: egui::Color32::from_rgb(40, 44, 51),
                item_border: egui::Color32::from_rgb(68, 74, 84),
                title: egui::Color32::from_rgb(230, 235, 242),
                update_link: egui::Color32::from_rgb(150, 205, 250),
                success: egui::Color32::from_rgb(64, 190, 128),
                warning: egui::Color32::from_rgb(235, 150, 70),
                error: egui::Color32::from_rgb(235, 95, 85),
                running: egui::Color32::from_rgb(105, 175, 250),
                primary_fill: egui::Color32::from_rgb(0, 125, 82),
                danger_fill: egui::Color32::from_rgb(190, 60, 50),
                text: egui::Color32::from_rgb(228, 232, 240),
                weak_text: egui::Color32::from_rgb(156, 164, 178),
                input_bg: egui::Color32::from_rgb(27, 30, 36),
                widget_fill: egui::Color32::from_rgb(45, 49, 57),
                widget_hover: egui::Color32::from_rgb(56, 62, 72),
                widget_active: egui::Color32::from_rgb(68, 76, 89),
                widget_border: egui::Color32::from_rgb(78, 85, 97),
                selection: egui::Color32::from_rgb(54, 96, 160),
            },
            Theme::Midnight => Palette {
                bg: egui::Color32::from_rgb(9, 13, 27),
                card_fill: egui::Color32::from_rgb(16, 23, 43),
                card_border: egui::Color32::from_rgb(38, 52, 88),
                item_fill: egui::Color32::from_rgb(22, 31, 56),
                item_border: egui::Color32::from_rgb(46, 62, 104),
                title: egui::Color32::from_rgb(226, 236, 255),
                update_link: egui::Color32::from_rgb(132, 186, 255),
                success: egui::Color32::from_rgb(70, 220, 165),
                warning: egui::Color32::from_rgb(255, 184, 110),
                error: egui::Color32::from_rgb(255, 112, 122),
                running: egui::Color32::from_rgb(125, 165, 250),
                primary_fill: egui::Color32::from_rgb(24, 128, 100),
                danger_fill: egui::Color32::from_rgb(196, 58, 84),
                text: egui::Color32::from_rgb(224, 234, 255),
                weak_text: egui::Color32::from_rgb(140, 156, 192),
                input_bg: egui::Color32::from_rgb(11, 17, 35),
                widget_fill: egui::Color32::from_rgb(24, 33, 60),
                widget_hover: egui::Color32::from_rgb(34, 47, 84),
                widget_active: egui::Color32::from_rgb(46, 64, 114),
                widget_border: egui::Color32::from_rgb(50, 66, 108),
                selection: egui::Color32::from_rgb(64, 95, 200),
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    bg: egui::Color32,
    card_fill: egui::Color32,
    card_border: egui::Color32,
    item_fill: egui::Color32,
    item_border: egui::Color32,
    title: egui::Color32,
    update_link: egui::Color32,
    success: egui::Color32,
    warning: egui::Color32,
    error: egui::Color32,
    running: egui::Color32,
    primary_fill: egui::Color32,
    danger_fill: egui::Color32,
    text: egui::Color32,
    weak_text: egui::Color32,
    input_bg: egui::Color32,
    widget_fill: egui::Color32,
    widget_hover: egui::Color32,
    widget_active: egui::Color32,
    widget_border: egui::Color32,
    selection: egui::Color32,
}

const ZOOM_PERCENTS: [u32; 4] = [90, 100, 110, 125];
const SETTINGS_VERSION: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedSettings {
    #[serde(default)]
    theme: Theme,
    #[serde(default = "default_zoom_percent")]
    zoom_percent: u32,
    #[serde(default = "default_settings_version")]
    version: u32,
}

fn default_zoom_percent() -> u32 {
    100
}

fn default_settings_version() -> u32 {
    SETTINGS_VERSION
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            theme: Theme::Light,
            zoom_percent: 100,
            version: SETTINGS_VERSION,
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| {
        PathBuf::from(base)
            .join("FileSqueezer")
            .join("settings.json")
    })
}

fn load_settings() -> PersistedSettings {
    let Some(path) = settings_path() else {
        return PersistedSettings::default();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return PersistedSettings::default();
    };
    let mut settings: PersistedSettings = serde_json::from_str(&text).unwrap_or_default();
    if !ZOOM_PERCENTS.contains(&settings.zoom_percent) {
        settings.zoom_percent = 100;
    }
    settings
}

fn save_settings(theme: Theme, zoom_percent: u32) {
    let Some(path) = settings_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let settings = PersistedSettings {
        theme,
        zoom_percent,
        version: SETTINGS_VERSION,
    };
    if let Ok(text) = serde_json::to_string_pretty(&settings) {
        let _ = std::fs::write(path, text);
    }
}

fn theme_visuals(theme: Theme) -> egui::Visuals {
    let p = theme.palette();
    let mut visuals = match theme {
        Theme::Light => egui::Visuals::light(),
        Theme::Dark | Theme::Midnight => egui::Visuals::dark(),
    };
    if theme != Theme::Light {
        visuals.panel_fill = p.bg;
        visuals.window_fill = p.card_fill;
        visuals.window_stroke = egui::Stroke::new(1.0, p.card_border);
        visuals.faint_bg_color = p.item_fill;
        visuals.extreme_bg_color = p.input_bg;
        visuals.text_edit_bg_color = Some(p.input_bg);
        visuals.selection.bg_fill = p.selection;
        visuals.selection.stroke = egui::Stroke::new(1.0, p.text);
        visuals.hyperlink_color = p.update_link;
        visuals.warn_fg_color = p.warning;
        visuals.error_fg_color = p.error;
        visuals.weak_text_color = Some(p.weak_text);
        visuals.widgets.noninteractive.bg_fill = p.card_fill;
        visuals.widgets.noninteractive.weak_bg_fill = p.card_fill;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.card_border);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text);
        visuals.widgets.inactive.bg_fill = p.widget_fill;
        visuals.widgets.inactive.weak_bg_fill = p.widget_fill;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.widget_border);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text);
        visuals.widgets.hovered.bg_fill = p.widget_hover;
        visuals.widgets.hovered.weak_bg_fill = p.widget_hover;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.running);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        visuals.widgets.active.bg_fill = p.widget_active;
        visuals.widgets.active.weak_bg_fill = p.widget_active;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.running);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        visuals.widgets.open.bg_fill = p.widget_hover;
        visuals.widgets.open.weak_bg_fill = p.widget_hover;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, p.running);
        visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    }
    visuals
}

fn apply_theme(ctx: &egui::Context, theme: Theme) {
    let visuals = theme_visuals(theme);
    let preference = match theme {
        Theme::Light => egui::ThemePreference::Light,
        Theme::Dark | Theme::Midnight => egui::ThemePreference::Dark,
    };
    ctx.set_theme(preference);
    ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Dark, visuals);
}

fn common_parent<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Option<PathBuf> {
    let mut iter = paths.into_iter();
    let first = iter.next()?;
    let first_parent = first
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let first_key =
        std::fs::canonicalize(first_parent).unwrap_or_else(|_| first_parent.to_path_buf());
    for path in iter {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let key = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        if key != first_key {
            return None;
        }
    }
    Some(first_parent.to_path_buf())
}

/// Creates the next free `Sıxılmış fayllar`, `Sıxılmış fayllar_1`, ... folder
/// in `parent` and returns its path.
fn create_result_subfolder(parent: &Path) -> Result<PathBuf, String> {
    let base = "Sıxılmış fayllar";
    let mut number = 0u32;
    loop {
        let name = if number == 0 {
            base.to_string()
        } else {
            format!("{base}_{number}")
        };
        let candidate = parent.join(&name);
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                number = number.saturating_add(1);
                if number == u32::MAX {
                    return Err("Sərbəst qovluq adı tapılmadı.".to_string());
                }
            }
            Err(error) => {
                return Err(format!(
                    "{} qovluğu yaradıla bilmədi: {error}",
                    candidate.display()
                ));
            }
        }
    }
}

fn finish_folder_after_run(folder: Option<PathBuf>, completed: usize) {
    let Some(folder) = folder else {
        return;
    };
    if completed > 0 {
        open_in_explorer(&folder, false);
    } else {
        let _ = std::fs::remove_dir(&folder);
    }
}

struct Startup {
    files: Vec<PathBuf>,
    auto_start: bool,
}

fn parse_startup() -> Startup {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let mut files = Vec::new();
    let mut squeeze_flag = false;
    for arg in &args {
        let text = arg.to_string_lossy();
        if text.eq_ignore_ascii_case("--squeeze") || text.eq_ignore_ascii_case("/squeeze") {
            squeeze_flag = true;
            continue;
        }
        if text.starts_with('-') || text.starts_with('/') {
            continue;
        }
        let path = PathBuf::from(arg);
        if path.is_file() && squeeze::is_supported(&path) {
            files.push(path);
        }
    }
    let auto_start = squeeze_flag && !files.is_empty();
    Startup { files, auto_start }
}

struct FileSqueezerApp {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    logo: Option<egui::TextureHandle>,
    queue: Vec<QueueItem>,
    output_dir: String,
    target_mb: f64,
    busy: bool,
    total: usize,
    finished: usize,
    current_fraction: f32,
    current_label: String,
    cancel_flag: Arc<AtomicBool>,
    taskbar_icon_applied: bool,
    theme: Theme,
    zoom_percent: u32,
    settings_open: bool,
    open_folder_after_run: Option<PathBuf>,
    status: String,
    status_error: bool,
    status_warn: bool,
    update_release: Option<update::Release>,
    update_checking: bool,
    update_downloading: bool,
    update_note: Option<String>,
    update_note_error: bool,
}

impl FileSqueezerApp {
    fn new(cc: &eframe::CreationContext<'_>, startup: Startup) -> Self {
        install_segoe_ui_fonts(&cc.egui_ctx);
        let settings = load_settings();
        apply_theme(&cc.egui_ctx, settings.theme);
        cc.egui_ctx
            .set_zoom_factor(settings.zoom_percent as f32 / 100.0);
        cc.egui_ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(5.0, 5.0);
            style.spacing.button_padding = egui::vec2(8.0, 3.0);
        });
        update::cleanup_downloads();

        let logo = image::load_from_memory(include_bytes!("../assets/FileSqueezer.png"))
            .ok()
            .map(|image| {
                let rgba = image.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                cc.egui_ctx
                    .load_texture("filesqueezer-logo", color, egui::TextureOptions::LINEAR)
            });

        let (tx, rx) = channel();
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            logo,
            queue: Vec::new(),
            output_dir: String::new(),
            target_mb: squeeze::DEFAULT_TARGET_MB,
            busy: false,
            total: 0,
            finished: 0,
            current_fraction: 0.0,
            current_label: String::new(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            taskbar_icon_applied: false,
            theme: settings.theme,
            zoom_percent: settings.zoom_percent,
            settings_open: false,
            open_folder_after_run: None,
            status: String::new(),
            status_error: false,
            status_warn: false,
            update_release: None,
            update_checking: false,
            update_downloading: false,
            update_note: None,
            update_note_error: false,
        };
        app.add_files(startup.files);
        if startup.auto_start {
            app.start_queue();
        }
        app.start_update_check();
        app
    }

    fn set_status(&mut self, text: impl Into<String>, error: bool, warn: bool) {
        self.status = text.into();
        self.status_error = error;
        self.status_warn = warn;
    }

    fn add_files(&mut self, paths: Vec<PathBuf>) {
        let mut added = 0usize;
        let mut unsupported: Vec<String> = Vec::new();
        let mut missing = 0usize;
        for path in paths {
            if !path.is_file() {
                missing += 1;
                continue;
            }
            if !squeeze::is_supported(&path) {
                let name = path
                    .file_name()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                unsupported.push(name);
                continue;
            }
            if self.queue.iter().any(|item| item.path == path) {
                continue;
            }
            self.queue.push(QueueItem {
                path,
                state: ItemState::Pending,
                report: None,
                error: None,
                progress: 0.0,
                progress_label: String::new(),
            });
            added += 1;
        }
        if added > 0 {
            if !self.busy {
                self.set_status(
                    format!(
                        "{} fayl növbəyə əlavə edildi. Sıxmaq üçün \"Sıx\" düyməsini basın.",
                        added
                    ),
                    false,
                    false,
                );
            }
        }
        if !unsupported.is_empty() {
            self.set_status(
                format!(
                    "Dəstəklənməyən fayl növü: {}. Dəstəklənənlər: {}",
                    unsupported.join(", "),
                    squeeze::SUPPORTED_EXTENSIONS.join(", ")
                ),
                true,
                false,
            );
        } else if missing > 0 && added == 0 {
            self.set_status("Seçilmiş fayl tapılmadı.", true, false);
        }
    }

    fn choose_files(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Sıxılacaq faylları seçin")
            .add_filter(
                "Office və PDF",
                &[
                    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm",
                    "potx", "ppsx", "pdf",
                ],
            )
            .add_filter("Bütün fayllar", &["*"]);
        if let Some(paths) = dialog.pick_files() {
            self.add_files(paths);
        }
    }

    fn choose_output_dir(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title("Çıxış qovluğunu seçin");
        let current = self.output_dir.trim();
        if !current.is_empty() && Path::new(current).is_dir() {
            dialog = dialog.set_directory(current);
        }
        if let Some(dir) = dialog.pick_folder() {
            self.output_dir = dir.to_string_lossy().to_string();
        }
    }

    fn start_queue(&mut self) {
        if self.busy {
            return;
        }
        if self.queue.is_empty() {
            self.set_status("Əvvəlcə Office və ya PDF faylı əlavə edin.", true, false);
            return;
        }
        let explicit_output = {
            let text = self.output_dir.trim();
            if text.is_empty() {
                None
            } else {
                let dir = PathBuf::from(text);
                if !dir.is_dir() {
                    self.set_status("Mövcud çıxış qovluğu seçin.", true, false);
                    return;
                }
                Some(dir)
            }
        };

        let mut jobs: Vec<(usize, PathBuf)> = Vec::new();
        for (index, item) in self.queue.iter().enumerate() {
            if item.state == ItemState::Pending {
                jobs.push((index, item.path.clone()));
            }
        }
        if jobs.is_empty() {
            // Every item already finished: run the whole queue again. The
            // outputs get fresh `_2`, `_3`, ... suffixes and nothing is
            // overwritten.
            for item in &mut self.queue {
                item.state = ItemState::Pending;
                item.report = None;
                item.error = None;
                item.progress = 0.0;
                item.progress_label.clear();
            }
            for (index, item) in self.queue.iter().enumerate() {
                jobs.push((index, item.path.clone()));
            }
        } else {
            for (index, _) in &jobs {
                let item = &mut self.queue[*index];
                item.state = ItemState::Pending;
                item.report = None;
                item.error = None;
                item.progress = 0.0;
                item.progress_label.clear();
            }
        }

        // When several files are squeezed without an explicit output folder,
        // collect them in a fresh "Sıxılmış fayllar" (then `_1`, `_2`, ...)
        // subfolder next to the sources and open it when the run finishes.
        let mut open_folder: Option<PathBuf> = None;
        let output_dir = if let Some(dir) = explicit_output {
            Some(dir)
        } else if jobs.len() > 1 {
            let paths: Vec<&Path> = jobs.iter().map(|(_, path)| path.as_path()).collect();
            if let Some(parent) = common_parent(paths) {
                match create_result_subfolder(&parent) {
                    Ok(folder) => {
                        open_folder = Some(folder.clone());
                        Some(folder)
                    }
                    Err(error) => {
                        self.set_status(error, true, false);
                        return;
                    }
                }
            } else {
                None
            }
        } else {
            None
        };
        self.open_folder_after_run = open_folder;

        let options = squeeze::Options {
            target_mb: self.target_mb,
        };
        self.busy = true;
        self.total = jobs.len();
        self.finished = 0;
        self.current_fraction = 0.0;
        self.current_label = "Hazırlanır...".to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = cancel_flag.clone();
        self.set_status(
            format!(
                "{} fayl {} MB hədəfinə sıxılır...",
                jobs.len(),
                format!("{:.1}", options.target_mb)
            ),
            false,
            false,
        );
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut stopped_early = false;
            for (index, path) in jobs {
                if cancel_flag.load(Ordering::SeqCst) {
                    stopped_early = true;
                    break;
                }
                let _ = tx.send(Msg::ItemStarted(index));
                ctx.request_repaint();
                let progress_tx = tx.clone();
                let progress_ctx = ctx.clone();
                let progress = |fraction: f32, label: &str| {
                    let _ = progress_tx.send(Msg::Progress {
                        fraction,
                        label: label.to_string(),
                    });
                    progress_ctx.request_repaint();
                };
                let is_cancelled = || cancel_flag.load(Ordering::SeqCst);
                let result = squeeze::squeeze_file_with_progress(
                    &path,
                    output_dir.as_deref(),
                    &options,
                    &progress,
                    &is_cancelled,
                );
                let was_cancelled = matches!(
                    &result,
                    Err(error) if squeeze::is_cancelled_error(error)
                );
                let _ = tx.send(Msg::ItemDone(index, result));
                ctx.request_repaint();
                if was_cancelled {
                    stopped_early = true;
                    break;
                }
            }
            let _ = tx.send(Msg::AllDone {
                cancelled: stopped_early,
            });
            ctx.request_repaint();
        });
    }

    fn cancel_all(&mut self) {
        if !self.busy {
            return;
        }
        self.cancel_flag.store(true, Ordering::SeqCst);
        self.current_label = "Ləğv edilir...".to_string();
        self.set_status("Ləğv edilir, cari fayl dayandırılır...", false, true);
    }

    fn start_update_check(&mut self) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        self.update_note = None;
        self.update_note_error = false;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = update::check_latest();
            let _ = tx.send(Msg::UpdateChecked(result));
            ctx.request_repaint();
        });
    }

    fn start_update_download(&mut self, release: update::Release) {
        if self.update_downloading {
            return;
        }
        let Some(url) = release.download_url.clone() else {
            self.update_note = Some(
                "Release-də FileSqueezer.exe faylı tapılmadı. Release səhifəsindən əl ilə yükləyin."
                    .to_string(),
            );
            self.update_note_error = true;
            return;
        };
        self.update_downloading = true;
        self.update_note = None;
        self.update_note_error = false;
        let dest = update::download_dir().join("FileSqueezer.exe");
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = update::download(&url, &dest).map(|_| dest);
            let _ = tx.send(Msg::UpdateReady(result));
            ctx.request_repaint();
        });
    }

    fn finish_run_status(&mut self, failures: usize, below_target: usize, successes: usize) {
        if failures > 0 {
            self.set_status(
                format!(
                    "{} fayl sıxılmadı. Xəta səbəbləri siyahıda göstərilib.",
                    failures
                ),
                true,
                false,
            );
        } else if below_target > 0 {
            self.set_status(
                format!(
                    "Sıxma tamamlandı. {} faylda hədəfə çatmaq mümkün olmadı; mümkün olan ən kiçik nəticə yazıldı.",
                    below_target
                ),
                false,
                true,
            );
        } else if successes > 0 {
            self.set_status(
                format!("Sıxma tamamlandı. {} fayl hədəf ölçüsünə çatdı.", successes),
                false,
                false,
            );
        }
    }

    fn handle_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Msg::ItemStarted(index) => {
                    if let Some(item) = self.queue.get_mut(index) {
                        item.state = ItemState::Running;
                        item.progress = 0.0;
                        item.progress_label = "Başlanır...".to_string();
                        let name = item
                            .path
                            .file_name()
                            .map(|value| value.to_string_lossy().to_string())
                            .unwrap_or_else(|| item.path.display().to_string());
                        let position = self.finished + 1;
                        self.current_fraction = 0.0;
                        self.current_label = item.progress_label.clone();
                        self.set_status(
                            format!("Sıxılır ({}/{}): {}", position, self.total, name),
                            false,
                            false,
                        );
                    }
                }
                Msg::Progress { fraction, label } => {
                    let fraction = fraction.clamp(0.0, 1.0);
                    self.current_fraction = fraction;
                    self.current_label = label.clone();
                    if let Some(item) = self
                        .queue
                        .iter_mut()
                        .find(|item| item.state == ItemState::Running)
                    {
                        item.progress = fraction;
                        item.progress_label = label;
                    }
                }
                Msg::ItemDone(index, result) => {
                    let cancelled =
                        matches!(&result, Err(error) if squeeze::is_cancelled_error(error));
                    if !cancelled {
                        self.finished += 1;
                    }
                    if let Some(item) = self.queue.get_mut(index) {
                        match result {
                            Ok(report) => {
                                item.report = Some(report);
                                item.state = ItemState::Done;
                                item.error = None;
                                item.progress = 1.0;
                                item.progress_label.clear();
                            }
                            Err(error) if squeeze::is_cancelled_error(&error) => {
                                // The file stays queued so pressing "Sıx" again
                                // continues where the run stopped.
                                item.error = None;
                                item.state = ItemState::Pending;
                                item.report = None;
                                item.progress = 0.0;
                                item.progress_label.clear();
                            }
                            Err(error) => {
                                item.error = Some(error);
                                item.state = ItemState::Failed;
                                item.report = None;
                                item.progress = 0.0;
                                item.progress_label.clear();
                            }
                        }
                    }
                    self.current_fraction = 0.0;
                }
                Msg::AllDone { cancelled } => {
                    self.busy = false;
                    self.cancel_flag.store(false, Ordering::SeqCst);
                    self.current_fraction = 0.0;
                    self.current_label.clear();
                    let open_folder = self.open_folder_after_run.take();
                    if cancelled {
                        let done = self
                            .queue
                            .iter()
                            .filter(|item| {
                                item.state == ItemState::Done || item.state == ItemState::Failed
                            })
                            .count();
                        let completed = self
                            .queue
                            .iter()
                            .filter(|item| item.state == ItemState::Done)
                            .count();
                        let pending = self
                            .queue
                            .iter()
                            .filter(|item| item.state == ItemState::Pending)
                            .count();
                        let text = if done == 0 {
                            format!("Sıxma ləğv edildi. {} fayl növbədə qaldı.", pending)
                        } else {
                            format!(
                                "Sıxma ləğv edildi. {} fayl tamamlandı, {} fayl növbədə qaldı.",
                                done, pending
                            )
                        };
                        finish_folder_after_run(open_folder, completed);
                        self.set_status(text, false, true);
                        continue;
                    }
                    let failures = self
                        .queue
                        .iter()
                        .filter(|item| item.state == ItemState::Failed)
                        .count();
                    let successes = self
                        .queue
                        .iter()
                        .filter(|item| item.state == ItemState::Done)
                        .count();
                    let below_target = self
                        .queue
                        .iter()
                        .filter(|item| {
                            item.state == ItemState::Done
                                && item
                                    .report
                                    .as_ref()
                                    .map(|report| !report.under_target())
                                    .unwrap_or(false)
                        })
                        .count();
                    finish_folder_after_run(open_folder, successes);
                    self.finish_run_status(failures, below_target, successes);
                }
                Msg::UpdateChecked(result) => {
                    self.update_checking = false;
                    match result {
                        Ok(Some(release)) => self.update_release = Some(release),
                        Ok(None) => {}
                        Err(error) => {
                            self.update_note = Some(format!(
                                "Yeniləmə yoxlanıldı, amma GitHub ilə əlaqə alınmadı: {}",
                                error
                            ));
                            self.update_note_error = true;
                        }
                    }
                }
                Msg::UpdateReady(result) => {
                    self.update_downloading = false;
                    match result {
                        Ok(path) => match update::apply_downloaded_update(&path) {
                            Ok(()) => {
                                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            Err(error) => {
                                self.update_note =
                                    Some(format!("Yeniləməni tətbiq etmək alınmadı: {}", error));
                                self.update_note_error = true;
                            }
                        },
                        Err(error) => {
                            self.update_note = Some(format!("Yeniləmə yüklənmədi: {}", error));
                            self.update_note_error = true;
                        }
                    }
                }
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| {
                    let path = file.path();
                    (!path.as_os_str().is_empty()).then(|| path.to_path_buf())
                })
                .collect()
        });
        if !dropped.is_empty() {
            self.add_files(dropped);
        }
    }

    fn card(&mut self, ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let p = self.theme.palette();
        let (fill, border) = (p.card_fill, p.card_border);
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(title).size(14.5).strong());
                ui.add_space(1.0);
                add(self, ui);
            });
    }

    /// Small, non-modal update notice shown at the bottom of the window.
    fn update_status_line(&mut self, ui: &mut egui::Ui) {
        if self.update_checking {
            ui.label(
                egui::RichText::new("Yeniləmələr GitHub-dan yoxlanılır...")
                    .small()
                    .weak(),
            );
            return;
        }
        if let Some(note) = &self.update_note {
            let color = if self.update_note_error {
                ui.visuals().weak_text_color()
            } else {
                ui.visuals().text_color()
            };
            ui.label(egui::RichText::new(note).small().color(color));
            return;
        }
        let Some(release) = self.update_release.clone() else {
            return;
        };
        let p = self.theme.palette();
        let text_color = p.update_link;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Yeni versiya v{} mövcuddur (hazırkı: v{}).",
                    release.version,
                    env!("CARGO_PKG_VERSION")
                ))
                .small()
                .color(text_color),
            );
            if self.update_downloading {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(egui::RichText::new("Yüklənir...").small().color(text_color));
            } else if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Yenilə")
                            .small()
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(p.primary_fill),
                )
                .clicked()
            {
                self.start_update_download(release.clone());
            }
            if ui.small_button("Burax").clicked() {
                self.update_release = None;
            }
            if ui.small_button("Release səhifəsi").clicked() {
                open_url(&release.html_url);
            }
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        let logo_id = self.logo.as_ref().map(|logo| logo.id());
        ui.horizontal(|ui| {
            if let Some(logo_id) = logo_id {
                ui.add(
                    egui::Image::new(egui::load::SizedTexture::new(
                        logo_id,
                        egui::vec2(38.0, 38.0),
                    ))
                    .fit_to_exact_size(egui::vec2(38.0, 38.0)),
                );
                ui.add_space(3.0);
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("FileSqueezer")
                            .size(21.0)
                            .strong()
                            .color(p.title),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(
                                self.settings_open,
                                egui::RichText::new("Görünüş").strong(),
                            )
                            .on_hover_text("Mövzu və interfeys ölçüsü ayarları")
                            .clicked()
                        {
                            self.settings_open = !self.settings_open;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Office (.xlsx, .docx, .pptx) və PDF fayllarını ölçü limitinə sıxır. \
                     Vərəqlər, slaydlar, mətn, düsturlar, səhifələr və şəkillər qalır; \
                     orijinal dəyişmir, yanında <ad>_1.<uzantı>, _2, ... yazılır.",
                    )
                    .small(),
                );
            });
        });
        ui.add_space(4.0);
    }

    fn files_card(&mut self, ui: &mut egui::Ui) {
        let supported = squeeze::SUPPORTED_EXTENSIONS.join(", ");
        self.card(ui, "Fayllar", |app, ui| {
            let p = app.theme.palette();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!app.busy, egui::Button::new("Fayl əlavə et..."))
                    .clicked()
                {
                    app.choose_files();
                }
                if ui
                    .add_enabled(
                        !app.busy && !app.queue.is_empty(),
                        egui::Button::new("Siyahını təmizlə"),
                    )
                    .clicked()
                {
                    app.queue.clear();
                    app.set_status("", false, false);
                }
                let pending = app
                    .queue
                    .iter()
                    .filter(|item| item.state == ItemState::Pending)
                    .count();
                if pending > 0 {
                    ui.label(
                        egui::RichText::new(format!("{} gözləyən fayl", pending))
                            .small()
                            .weak(),
                    );
                }
            });
            ui.label(
                egui::RichText::new(format!("Dəstəklənən formatlar: {}", supported))
                    .small()
                    .weak(),
            );

            if app.queue.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Faylları bu pəncərəyə sürüşdürüb buraxın və ya \"Fayl əlavə et...\" düyməsini basın.",
                    )
                    .weak(),
                );
                return;
            }

            ui.add_space(4.0);
            let mut show_file: Option<PathBuf> = None;
            let mut remove_index: Option<usize> = None;
            egui::ScrollArea::vertical()
                .id_salt("queue_scroll")
                .max_height(150.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let count = app.queue.len();
                    for index in 0..count {
                        let item = &app.queue[index];
                        let (fill, border) = (p.item_fill, p.item_border);
                        egui::Frame::new()
                            .fill(fill)
                            .stroke(egui::Stroke::new(1.0, border))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let name = item
                                    .path
                                    .file_name()
                                    .map(|value| value.to_string_lossy().to_string())
                                    .unwrap_or_else(|| item.path.display().to_string());
                                ui.horizontal(|ui| {
                                    let (badge, color) = match item.state {
                                        ItemState::Pending => ("Gözləyir", ui.visuals().weak_text_color()),
                                        ItemState::Running => ("Sıxılır...", p.running),
                                        ItemState::Done => {
                                            let reached = item
                                                .report
                                                .as_ref()
                                                .map(|report| report.under_target())
                                                .unwrap_or(false);
                                            if reached {
                                                ("Hazır", p.success)
                                            } else {
                                                ("Maksimum sıxıldı", p.warning)
                                            }
                                        }
                                        ItemState::Failed => ("Xəta", p.error),
                                    };
                                    ui.label(egui::RichText::new(badge).strong().color(color));
                                    ui.label(egui::RichText::new(name).strong());
                                    if item.state == ItemState::Running {
                                        ui.add(egui::Spinner::new().size(14.0));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if item.state == ItemState::Done {
                                            if ui.small_button("Faylı göstər").clicked() {
                                                show_file = Some(item.path.clone());
                                            }
                                        } else if item.state == ItemState::Pending && !app.busy {
                                            if ui.small_button("Sil").clicked() {
                                                remove_index = Some(index);
                                            }
                                        }
                                    });
                                });
                                match item.state {
                                    ItemState::Done => {
                                        if let Some(report) = &item.report {
                                            let outcome = if report.under_target() {
                                                "hədəfə çatdı".to_string()
                                            } else {
                                                "hədəfə çatmadı, maksimum sıxıldı".to_string()
                                            };
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} → {} ({}% azalma) · {} · JPEG keyfiyyəti {}",
                                                    squeeze::format_bytes(report.original_bytes),
                                                    squeeze::format_bytes(report.output_bytes),
                                                    format!("{:.1}", report.saved_percent()),
                                                    outcome,
                                                    report.quality
                                                ))
                                                .small(),
                                            );
                                            if let Some(limit) = report.max_dimension {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "Şəkillərin maks. ölçüsü: {} px",
                                                        limit
                                                    ))
                                                    .small()
                                                    .weak(),
                                                );
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Çıxış: {}",
                                                    report.output.display()
                                                ))
                                                .small()
                                                .weak(),
                                            );
                                        }
                                    }
                                    ItemState::Failed => {
                                        ui.label(
                                            egui::RichText::new(
                                                item.error
                                                    .as_deref()
                                                    .unwrap_or("Naməlum xəta"),
                                            )
                                            .small()
                                            .color(p.error),
                                        );
                                    }
                                    ItemState::Running => {
                                        let label = if item.progress_label.is_empty() {
                                            "Şəkillər yenidən sıxılır...".to_string()
                                        } else {
                                            item.progress_label.clone()
                                        };
                                        ui.add(
                                            egui::ProgressBar::new(item.progress.clamp(0.0, 1.0))
                                                .animate(true)
                                                .desired_height(12.0)
                                                .text(egui::RichText::new(label).small()),
                                        );
                                    }
                                    ItemState::Pending => {
                                        ui.label(
                                            egui::RichText::new(
                                                item.path.display().to_string(),
                                            )
                                            .small()
                                            .weak(),
                                        );
                                    }
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
            if let Some(index) = remove_index {
                if index < app.queue.len() && app.queue[index].state == ItemState::Pending {
                    app.queue.remove(index);
                }
            }
            if let Some(path) = show_file {
                if let Some(report) = app
                    .queue
                    .iter()
                    .find(|item| item.path == path)
                    .and_then(|item| item.report.as_ref())
                {
                    open_in_explorer(&report.output, true);
                }
            }
        });
    }

    fn output_card(&mut self, ui: &mut egui::Ui) {
        self.card(ui, "Çıxış və hədəf", |app, ui| {
            ui.horizontal(|ui| {
                ui.label("Çıxış qovluğu:");
                let buttons = 190.0;
                let width = (ui.available_width() - buttons).max(80.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.output_dir)
                        .desired_width(width)
                        .hint_text("boşdursa: bir fayl yanında, bir neçəsi \"Sıxılmış fayllar\" qovluğunda"),
                );
                if ui
                    .add_enabled(!app.busy, egui::Button::new("Qovluq seç..."))
                    .clicked()
                {
                    app.choose_output_dir();
                }
                if ui
                    .add_enabled(
                        !app.busy && !app.output_dir.is_empty(),
                        egui::Button::new("Eyni qovluq"),
                    )
                    .clicked()
                {
                    app.output_dir.clear();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Hədəf ölçüsü:");
                ui.add_enabled(
                    !app.busy,
                    egui::DragValue::new(&mut app.target_mb)
                        .range(0.1..=100.0)
                        .speed(0.1)
                        .suffix(" MB"),
                );
                ui.label(
                    egui::RichText::new("Çıxış faylı həmişə <ad>_1, <ad>_2, ... adı ilə yazılır.")
                        .small(),
                );
            });
            ui.label(
                egui::RichText::new(
                    "JPEG keyfiyyəti (92 → 16) və şəkil ölçüsü (2400 → 180 px) avtomatik azaldılır; hədəf mümkün olmasa ən kiçik nəticə yazılır.",
                )
                .small()
                .weak(),
            );
        });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = self.settings_open;
        let mut new_theme: Option<Theme> = None;
        let mut new_zoom: Option<u32> = None;
        egui::Window::new("Görünüş ayarları")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(300.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Mövzu").strong());
                ui.add_space(2.0);
                for theme in Theme::ALL {
                    if ui
                        .selectable_value(&mut self.theme, theme, theme.label())
                        .changed()
                    {
                        new_theme = Some(theme);
                    }
                    ui.label(egui::RichText::new(theme.description()).small().weak());
                    ui.add_space(2.0);
                }
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(egui::RichText::new("İnterfeys ölçüsü").strong());
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for percent in ZOOM_PERCENTS {
                        let label = format!("{percent}%");
                        if ui
                            .selectable_value(&mut self.zoom_percent, percent, label)
                            .changed()
                        {
                            new_zoom = Some(percent);
                        }
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Dəyişiklik dərhal tətbiq olunur və yadda saxlanılır.")
                        .small()
                        .weak(),
                );
            });
        self.settings_open = open;
        if let Some(theme) = new_theme {
            apply_theme(ctx, theme);
            save_settings(self.theme, self.zoom_percent);
            ctx.request_repaint();
        }
        if let Some(percent) = new_zoom {
            self.zoom_percent = percent;
            ctx.set_zoom_factor(percent as f32 / 100.0);
            save_settings(self.theme, self.zoom_percent);
            ctx.request_repaint();
        }
    }
}

impl eframe::App for FileSqueezerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if !self.taskbar_icon_applied {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = _frame.window_handle() {
                if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                    set_native_window_icon(win32.hwnd.get() as *mut c_void);
                    self.taskbar_icon_applied = true;
                }
            }
        }
        #[cfg(not(windows))]
        {
            self.taskbar_icon_applied = true;
        }

        let ctx = ui.ctx().clone();
        self.handle_messages();
        self.handle_dropped_files(&ctx);

        if self.busy || self.update_checking || self.update_downloading {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        let p = self.theme.palette();
        let bg = p.bg;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.header(ui);
                        self.files_card(ui);
                        ui.add_space(4.0);
                        self.output_card(ui);
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            let label = if self.busy {
                                "Sıxılır..."
                            } else if self
                                .queue
                                .iter()
                                .any(|item| item.state == ItemState::Pending)
                            {
                                "Sıx"
                            } else if self.queue.is_empty() {
                                "Sıx"
                            } else {
                                "Yenidən sıx"
                            };
                            let button = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(15.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(if self.busy {
                                egui::Color32::from_gray(130)
                            } else {
                                p.primary_fill
                            })
                            .min_size(egui::vec2(145.0, 34.0));
                            if ui.add_enabled(!self.busy, button).clicked() {
                                self.start_queue();
                            }

                            let cancel_requested = self.cancel_flag.load(Ordering::SeqCst);
                            let cancel_enabled = self.busy && !cancel_requested;
                            let cancel_label = if cancel_requested {
                                "Ləğv edilir..."
                            } else {
                                "Hamısını ləğv et"
                            };
                            let cancel_button = egui::Button::new(
                                egui::RichText::new(cancel_label)
                                    .size(15.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(if cancel_enabled {
                                p.danger_fill
                            } else {
                                egui::Color32::from_gray(130)
                            })
                            .min_size(egui::vec2(165.0, 34.0));
                            if ui.add_enabled(cancel_enabled, cancel_button).clicked() {
                                self.cancel_all();
                            }
                            if self.busy && !cancel_requested {
                                ui.add(egui::Spinner::new());
                            }
                        });

                        if self.busy {
                            let total = self.total.max(1) as f32;
                            let overall = ((self.finished as f32 + self.current_fraction) / total)
                                .clamp(0.0, 1.0);
                            let cancelling = self.cancel_flag.load(Ordering::SeqCst);
                            let bar_text = if cancelling {
                                "Ləğv edilir...".to_string()
                            } else if self.current_label.is_empty() {
                                "Sıxılır...".to_string()
                            } else {
                                format!(
                                    "{}  ({}/{})",
                                    self.current_label,
                                    (self.finished + 1).min(self.total),
                                    self.total
                                )
                            };
                            ui.add_space(4.0);
                            ui.add(
                                egui::ProgressBar::new(overall)
                                    .animate(!cancelling)
                                    .desired_height(16.0)
                                    .text(egui::RichText::new(bar_text).small())
                                    .show_percentage(),
                            );
                        }

                        if !self.status.is_empty() {
                            ui.add_space(3.0);
                            let color = if self.status_error {
                                p.error
                            } else if self.status_warn {
                                p.warning
                            } else if self.busy {
                                ui.visuals().weak_text_color()
                            } else {
                                p.success
                            };
                            ui.label(egui::RichText::new(&self.status).color(color));
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "FileSqueezer v{}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .small()
                                .weak(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            !self.update_checking,
                                            egui::Button::new(
                                                egui::RichText::new(if self.update_checking {
                                                    "Yoxlanılır..."
                                                } else {
                                                    "Yeniləməni yoxla"
                                                })
                                                .small(),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.start_update_check();
                                    }
                                    if ui
                                        .add(egui::Button::new(
                                            egui::RichText::new("GitHub").small(),
                                        ))
                                        .clicked()
                                    {
                                        open_url(&update::releases_url());
                                    }
                                },
                            );
                        });
                        ui.add_space(2.0);
                        self.update_status_line(ui);
                    });
            });

        self.settings_window(&ctx);

        let hovering = ctx.input(|input| !input.raw.hovered_files.is_empty());
        if hovering {
            let screen = ui.max_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("drop_overlay"),
            ));
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(160));
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "Faylları buraxın",
                egui::FontId::proportional(26.0),
                egui::Color32::WHITE,
            );
        }
    }
}

fn install_segoe_ui_fonts(ctx: &egui::Context) {
    let mut candidates = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        candidates.push(PathBuf::from(windir).join("Fonts").join("segoeui.ttf"));
    }
    candidates.push(PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts")
                .join("segoeui.ttf"),
        );
    }
    let Some(bytes) = candidates.iter().find_map(|path| std::fs::read(path).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    let font = egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
        y_offset_factor: -0.11,
        ..Default::default()
    });
    fonts
        .font_data
        .insert("segoe-ui".to_owned(), Arc::new(font));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "segoe-ui".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn open_in_explorer(path: &Path, select_file: bool) {
    let mut command = std::process::Command::new("explorer");
    if select_file {
        command.arg(format!("/select,{}", path.display()));
    } else {
        command.arg(path);
    }
    let _ = command.spawn();
}

fn open_url(url: &str) {
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
}

/// Sets both the small window icon and the large taskbar icon from the icon
/// resource embedded into the executable.  winit's own `set_window_icon` only
/// assigns the small icon, which leaves the Windows taskbar button without the
/// application logo.
#[cfg(windows)]
fn set_native_window_icon(hwnd: *mut c_void) {
    #[link(name = "user32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetSystemMetrics(index: i32) -> i32;
        fn LoadImageW(
            hinst: *mut c_void,
            name: *const u16,
            typ: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> *mut c_void;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    }
    const IMAGE_ICON: u32 = 1;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;
    const ICON_RESOURCE_ID: usize = 1;
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        if instance.is_null() {
            return;
        }
        let big = LoadImageW(
            instance,
            ICON_RESOURCE_ID as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON).max(32),
            GetSystemMetrics(SM_CYICON).max(32),
            0,
        );
        if !big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, big as isize);
        }
        let small = LoadImageW(
            instance,
            ICON_RESOURCE_ID as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON).max(16),
            GetSystemMetrics(SM_CYSMICON).max(16),
            0,
        );
        if !small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small as isize);
        }
    }
}

fn window_icon() -> Option<Arc<egui::IconData>> {
    let image = image::load_from_memory(include_bytes!("../assets/FileSqueezer256.png")).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result<()> {
    let startup = parse_startup();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([640.0, 620.0])
        .with_min_inner_size([500.0, 470.0])
        .with_title("FileSqueezer");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "FileSqueezer",
        options,
        Box::new(move |cc| Ok(Box::new(FileSqueezerApp::new(cc, startup)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "filesqueezer-test-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn subfolder_names_increment() {
        let dir = temp_dir("subfolder");
        let first = create_result_subfolder(&dir).unwrap();
        let second = create_result_subfolder(&dir).unwrap();
        let third = create_result_subfolder(&dir).unwrap();
        assert_eq!(
            first.file_name().unwrap().to_string_lossy(),
            "Sıxılmış fayllar"
        );
        assert_eq!(
            second.file_name().unwrap().to_string_lossy(),
            "Sıxılmış fayllar_1"
        );
        assert_eq!(
            third.file_name().unwrap().to_string_lossy(),
            "Sıxılmış fayllar_2"
        );
        assert!(first.is_dir() && second.is_dir() && third.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn common_parent_matches_shared_folder() {
        let dir = temp_dir("common");
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let a = dir.join("a.docx");
        let b = dir.join("b.docx");
        let c = sub.join("c.docx");
        let shared = common_parent([a.as_path(), b.as_path()]).unwrap();
        assert_eq!(
            std::fs::canonicalize(shared).unwrap(),
            std::fs::canonicalize(&dir).unwrap()
        );
        assert!(common_parent([a.as_path(), c.as_path()]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_and_settings_roundtrip() {
        let settings = PersistedSettings {
            theme: Theme::Midnight,
            zoom_percent: 110,
            version: SETTINGS_VERSION,
        };
        let text = serde_json::to_string(&settings).unwrap();
        let parsed: PersistedSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.theme, Theme::Midnight);
        assert_eq!(parsed.zoom_percent, 110);
        assert_eq!(
            Theme::ALL.map(Theme::label),
            ["İşıqlı", "Qaranlıq", "Gecə yarısı"]
        );
        let old: PersistedSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(old.zoom_percent, 100);
        let midnight = Theme::Midnight.palette();
        assert!(midnight.bg.r() < 20 && midnight.bg.b() > midnight.bg.r());
    }
}
