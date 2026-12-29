//! FileSqueezer - shrink Office and PDF files under a size limit by
//! recompressing the pictures already inside them. The original file is never
//! modified; a new `<stem>_1.<ext>` copy is written next to it.

#![windows_subsystem = "windows"]

mod i18n;
mod squeeze;
mod update;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;

use i18n::Language;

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

    fn label(self, language: Language) -> &'static str {
        match self {
            Theme::Light => language.theme_light(),
            Theme::Dark => language.theme_dark(),
            Theme::Midnight => language.theme_midnight(),
        }
    }

    fn description(self, language: Language) -> &'static str {
        match self {
            Theme::Light => language.theme_light_description(),
            Theme::Dark => language.theme_dark_description(),
            Theme::Midnight => language.theme_midnight_description(),
        }
    }

    fn palette(self) -> Palette {
        match self {
            Theme::Light => Palette {
                bg: egui::Color32::from_rgb(0xeb, 0xf2, 0xfc),
                hero_fill: egui::Color32::from_rgb(0xdd, 0xea, 0xfc),
                hero_border: egui::Color32::from_rgb(0xae, 0xc8, 0xee),
                card_fill: egui::Color32::WHITE,
                card_border: egui::Color32::from_rgb(0xbd, 0xd0, 0xea),
                item_fill: egui::Color32::from_rgb(0xf1, 0xf6, 0xfe),
                item_border: egui::Color32::from_rgb(0xc5, 0xd7, 0xef),
                title: egui::Color32::from_rgb(0x10, 0x25, 0x42),
                accent: egui::Color32::from_rgb(0x1a, 0x63, 0xcc),
                accent_soft: egui::Color32::from_rgb(0xd2, 0xe3, 0xfc),
                accent_border: egui::Color32::from_rgb(0x7f, 0xad, 0xea),
                primary_fill: egui::Color32::from_rgb(0x1d, 0x64, 0xd0),
                primary_hover: egui::Color32::from_rgb(0x2d, 0x75, 0xe5),
                primary_active: egui::Color32::from_rgb(0x16, 0x50, 0xae),
                primary_border: egui::Color32::from_rgb(0x12, 0x42, 0x90),
                danger_fill: egui::Color32::from_rgb(0xc2, 0x37, 0x4a),
                danger_hover: egui::Color32::from_rgb(0xd5, 0x48, 0x5b),
                danger_active: egui::Color32::from_rgb(0xa1, 0x2a, 0x3b),
                danger_border: egui::Color32::from_rgb(0x86, 0x20, 0x30),
                button_fill: egui::Color32::from_rgb(0xef, 0xf5, 0xff),
                button_hover: egui::Color32::from_rgb(0xdd, 0xea, 0xfc),
                button_active: egui::Color32::from_rgb(0xc7, 0xdc, 0xf8),
                button_border: egui::Color32::from_rgb(0x9d, 0xb9, 0xe0),
                button_text: egui::Color32::from_rgb(0x17, 0x33, 0x58),
                update_link: egui::Color32::from_rgb(0x1a, 0x63, 0xcc),
                success: egui::Color32::from_rgb(0x0b, 0x7d, 0x5b),
                warning: egui::Color32::from_rgb(0xa3, 0x5a, 0x00),
                error: egui::Color32::from_rgb(0xb5, 0x30, 0x3e),
                running: egui::Color32::from_rgb(0x1a, 0x63, 0xcc),
                text: egui::Color32::from_rgb(0x18, 0x28, 0x40),
                weak_text: egui::Color32::from_rgb(0x56, 0x69, 0x86),
                input_bg: egui::Color32::WHITE,
                selection: egui::Color32::from_rgb(0xb8, 0xd3, 0xf7),
            },
            Theme::Dark => Palette {
                bg: egui::Color32::from_rgb(0x10, 0x16, 0x24),
                hero_fill: egui::Color32::from_rgb(0x19, 0x24, 0x3b),
                hero_border: egui::Color32::from_rgb(0x32, 0x49, 0x73),
                card_fill: egui::Color32::from_rgb(0x18, 0x22, 0x38),
                card_border: egui::Color32::from_rgb(0x33, 0x49, 0x6f),
                item_fill: egui::Color32::from_rgb(0x20, 0x2d, 0x49),
                item_border: egui::Color32::from_rgb(0x3b, 0x54, 0x80),
                title: egui::Color32::from_rgb(0xee, 0xf3, 0xff),
                accent: egui::Color32::from_rgb(0x72, 0xad, 0xff),
                accent_soft: egui::Color32::from_rgb(0x23, 0x3d, 0x67),
                accent_border: egui::Color32::from_rgb(0x4a, 0x7e, 0xd0),
                primary_fill: egui::Color32::from_rgb(0x2d, 0x6c, 0xd8),
                primary_hover: egui::Color32::from_rgb(0x3d, 0x7e, 0xeb),
                primary_active: egui::Color32::from_rgb(0x24, 0x58, 0xb8),
                primary_border: egui::Color32::from_rgb(0x1d, 0x47, 0x99),
                danger_fill: egui::Color32::from_rgb(0xb8, 0x37, 0x4d),
                danger_hover: egui::Color32::from_rgb(0xd0, 0x49, 0x5f),
                danger_active: egui::Color32::from_rgb(0x97, 0x2a, 0x3e),
                danger_border: egui::Color32::from_rgb(0x7b, 0x20, 0x32),
                button_fill: egui::Color32::from_rgb(0x24, 0x33, 0x52),
                button_hover: egui::Color32::from_rgb(0x30, 0x44, 0x6b),
                button_active: egui::Color32::from_rgb(0x3c, 0x56, 0x86),
                button_border: egui::Color32::from_rgb(0x42, 0x5c, 0x8c),
                button_text: egui::Color32::from_rgb(0xe6, 0xef, 0xff),
                update_link: egui::Color32::from_rgb(0x8c, 0xbf, 0xff),
                success: egui::Color32::from_rgb(0x4d, 0xd3, 0x9e),
                warning: egui::Color32::from_rgb(0xf2, 0xb6, 0x5f),
                error: egui::Color32::from_rgb(0xff, 0x7d, 0x8b),
                running: egui::Color32::from_rgb(0x7f, 0xb6, 0xff),
                text: egui::Color32::from_rgb(0xe8, 0xee, 0xfb),
                weak_text: egui::Color32::from_rgb(0x94, 0xa8, 0xc9),
                input_bg: egui::Color32::from_rgb(0x0e, 0x14, 0x22),
                selection: egui::Color32::from_rgb(0x2f, 0x59, 0x99),
            },
            Theme::Midnight => Palette {
                bg: egui::Color32::from_rgb(0x08, 0x0a, 0x1a),
                hero_fill: egui::Color32::from_rgb(0x12, 0x15, 0x39),
                hero_border: egui::Color32::from_rgb(0x35, 0x38, 0x84),
                card_fill: egui::Color32::from_rgb(0x11, 0x15, 0x36),
                card_border: egui::Color32::from_rgb(0x30, 0x36, 0x7c),
                item_fill: egui::Color32::from_rgb(0x19, 0x1e, 0x48),
                item_border: egui::Color32::from_rgb(0x3c, 0x45, 0x98),
                title: egui::Color32::from_rgb(0xf1, 0xee, 0xff),
                accent: egui::Color32::from_rgb(0xa1, 0x91, 0xff),
                accent_soft: egui::Color32::from_rgb(0x2b, 0x26, 0x66),
                accent_border: egui::Color32::from_rgb(0x6d, 0x5f, 0xe0),
                primary_fill: egui::Color32::from_rgb(0x5b, 0x48, 0xe0),
                primary_hover: egui::Color32::from_rgb(0x6f, 0x5d, 0xf2),
                primary_active: egui::Color32::from_rgb(0x48, 0x37, 0xc2),
                primary_border: egui::Color32::from_rgb(0x35, 0x28, 0x9d),
                danger_fill: egui::Color32::from_rgb(0xc1, 0x36, 0x6b),
                danger_hover: egui::Color32::from_rgb(0xd9, 0x49, 0x7e),
                danger_active: egui::Color32::from_rgb(0xa0, 0x2a, 0x56),
                danger_border: egui::Color32::from_rgb(0x7f, 0x20, 0x44),
                button_fill: egui::Color32::from_rgb(0x20, 0x25, 0x59),
                button_hover: egui::Color32::from_rgb(0x2d, 0x34, 0x75),
                button_active: egui::Color32::from_rgb(0x3a, 0x44, 0x91),
                button_border: egui::Color32::from_rgb(0x4c, 0x56, 0xac),
                button_text: egui::Color32::from_rgb(0xe9, 0xe6, 0xff),
                update_link: egui::Color32::from_rgb(0xb9, 0xae, 0xff),
                success: egui::Color32::from_rgb(0x55, 0xe0, 0xb8),
                warning: egui::Color32::from_rgb(0xff, 0xc1, 0x73),
                error: egui::Color32::from_rgb(0xff, 0x7c, 0x98),
                running: egui::Color32::from_rgb(0xb3, 0xa5, 0xff),
                text: egui::Color32::from_rgb(0xe9, 0xe6, 0xff),
                weak_text: egui::Color32::from_rgb(0x9c, 0x9c, 0xcf),
                input_bg: egui::Color32::from_rgb(0x0b, 0x0e, 0x25),
                selection: egui::Color32::from_rgb(0x4b, 0x3f, 0xaa),
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    bg: egui::Color32,
    hero_fill: egui::Color32,
    hero_border: egui::Color32,
    card_fill: egui::Color32,
    card_border: egui::Color32,
    item_fill: egui::Color32,
    item_border: egui::Color32,
    title: egui::Color32,
    accent: egui::Color32,
    accent_soft: egui::Color32,
    accent_border: egui::Color32,
    primary_fill: egui::Color32,
    primary_hover: egui::Color32,
    primary_active: egui::Color32,
    primary_border: egui::Color32,
    danger_fill: egui::Color32,
    danger_hover: egui::Color32,
    danger_active: egui::Color32,
    danger_border: egui::Color32,
    button_fill: egui::Color32,
    button_hover: egui::Color32,
    button_active: egui::Color32,
    button_border: egui::Color32,
    button_text: egui::Color32,
    update_link: egui::Color32,
    success: egui::Color32,
    warning: egui::Color32,
    error: egui::Color32,
    running: egui::Color32,
    text: egui::Color32,
    weak_text: egui::Color32,
    input_bg: egui::Color32,
    selection: egui::Color32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
enum LimitMode {
    #[default]
    #[serde(rename = "per_file")]
    PerFile,
    #[serde(rename = "combined")]
    Combined,
}

impl LimitMode {
    const ALL: [LimitMode; 2] = [LimitMode::PerFile, LimitMode::Combined];

    fn label(self, language: Language) -> &'static str {
        match self {
            LimitMode::PerFile => language.limit_mode_per_file(),
            LimitMode::Combined => language.limit_mode_combined(),
        }
    }

    fn description(self, language: Language) -> &'static str {
        match self {
            LimitMode::PerFile => language.limit_mode_per_file_description(),
            LimitMode::Combined => language.limit_mode_combined_description(),
        }
    }
}

fn png_mode_label(mode: squeeze::PngConversion, language: Language) -> &'static str {
    match mode {
        squeeze::PngConversion::Auto => language.png_mode_auto(),
        squeeze::PngConversion::Always => language.png_mode_always(),
        squeeze::PngConversion::Keep => language.png_mode_keep(),
    }
}

fn png_mode_description(mode: squeeze::PngConversion, language: Language) -> &'static str {
    match mode {
        squeeze::PngConversion::Auto => language.png_mode_auto_description(),
        squeeze::PngConversion::Always => language.png_mode_always_description(),
        squeeze::PngConversion::Keep => language.png_mode_keep_description(),
    }
}

const ZOOM_PERCENTS: [u32; 4] = [90, 100, 110, 125];
const SETTINGS_VERSION: u32 = 4;

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedSettings {
    #[serde(default)]
    theme: Theme,
    #[serde(default)]
    language: Language,
    #[serde(default = "default_zoom_percent")]
    zoom_percent: u32,
    #[serde(default = "default_target_mb")]
    target_mb: f64,
    #[serde(default)]
    png_conversion: squeeze::PngConversion,
    #[serde(default)]
    limit_mode: LimitMode,
    #[serde(default = "default_settings_version")]
    version: u32,
}

fn default_zoom_percent() -> u32 {
    100
}

fn default_target_mb() -> f64 {
    squeeze::DEFAULT_TARGET_MB
}

fn default_settings_version() -> u32 {
    SETTINGS_VERSION
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            theme: Theme::Light,
            language: Language::Azerbaijani,
            zoom_percent: 100,
            target_mb: default_target_mb(),
            png_conversion: squeeze::PngConversion::Auto,
            limit_mode: LimitMode::PerFile,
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
    parse_settings(&text)
}

fn parse_settings(text: &str) -> PersistedSettings {
    // Notepad and PowerShell can write a UTF-8 BOM; serde_json rejects it.
    let text = text.trim_start_matches('\u{feff}');
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return PersistedSettings::default();
    };
    let Some(object) = value.as_object() else {
        return PersistedSettings::default();
    };
    let read = |key: &str| object.get(key);
    // Read each field on its own so one unknown or damaged value (for
    // example a setting written by a newer build) never discards the rest.
    let mut settings = PersistedSettings {
        theme: read("theme")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default(),
        language: read("language")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default(),
        zoom_percent: read("zoom_percent")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(100),
        target_mb: read("target_mb")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or_else(default_target_mb),
        png_conversion: read("png_conversion")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default(),
        limit_mode: read("limit_mode")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default(),
        version: read("version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(SETTINGS_VERSION),
    };
    if !ZOOM_PERCENTS.contains(&settings.zoom_percent) {
        settings.zoom_percent = 100;
    }
    if !settings.target_mb.is_finite() || !(0.1..=100.0).contains(&settings.target_mb) {
        settings.target_mb = default_target_mb();
    }
    settings.version = SETTINGS_VERSION;
    settings
}

fn save_settings(
    theme: Theme,
    language: Language,
    zoom_percent: u32,
    target_mb: f64,
    png_conversion: squeeze::PngConversion,
    limit_mode: LimitMode,
) {
    let Some(path) = settings_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let target_mb = if target_mb.is_finite() {
        target_mb.clamp(0.1, 100.0)
    } else {
        default_target_mb()
    };
    let settings = PersistedSettings {
        theme,
        language,
        zoom_percent,
        target_mb,
        png_conversion,
        limit_mode,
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
    let dark = theme != Theme::Light;
    let line = if dark { 1.0 } else { 1.2 };
    visuals.dark_mode = dark;
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card_fill;
    visuals.window_stroke = egui::Stroke::new(line, p.card_border);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.faint_bg_color = p.item_fill;
    visuals.extreme_bg_color = p.input_bg;
    visuals.text_edit_bg_color = Some(p.input_bg);
    visuals.selection.bg_fill = p.selection;
    visuals.selection.stroke = egui::Stroke::new(1.0, p.accent);
    visuals.hyperlink_color = p.accent;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.error;
    visuals.weak_text_color = Some(p.weak_text);
    visuals.widgets.noninteractive.bg_fill = p.card_fill;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(line, p.card_border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text);
    visuals.widgets.inactive.bg_fill = p.button_fill;
    visuals.widgets.inactive.weak_bg_fill = p.button_fill;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(line, p.button_border);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.button_text);
    visuals.widgets.hovered.bg_fill = p.button_hover;
    visuals.widgets.hovered.weak_bg_fill = p.button_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(line, p.accent);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.title);
    visuals.widgets.active.bg_fill = p.button_active;
    visuals.widgets.active.weak_bg_fill = p.button_active;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(line, p.accent_border);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.title);
    visuals.widgets.open.bg_fill = p.button_hover;
    visuals.widgets.open.weak_bg_fill = p.button_hover;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(line, p.accent);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, p.title);
    for widgets in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widgets.expansion = 0.0;
        widgets.corner_radius = egui::CornerRadius::same(7);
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonEmphasis {
    Normal,
    Primary,
    Danger,
}

/// Every button in the app goes through this helper so it always has a tinted
/// frame, and its fill and outline ease between idle, hovered and pressed
/// states instead of snapping between them.
fn show_button(
    ui: &mut egui::Ui,
    p: &Palette,
    enabled: bool,
    selected: Option<bool>,
    emphasis: ButtonEmphasis,
    button: egui::Button<'_>,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.next_auto_id();
    let pointer = ctx.input(|input| input.pointer.hover_pos());
    let previous_rect = ctx.read_response(id).and_then(|response| {
        let rect = response.rect;
        (rect.is_positive() && rect.is_finite()).then_some(rect)
    });
    let hovered =
        enabled && pointer.is_some_and(|pos| previous_rect.is_some_and(|rect| rect.contains(pos)));
    let pressed = hovered && ctx.input(|input| input.pointer.primary_down());
    let hover_t = if enabled {
        ctx.animate_bool_with_time(id.with("hover_fade"), hovered, 0.13)
    } else {
        0.0
    };
    let press_t = if enabled {
        ctx.animate_bool_with_time(id.with("press_fade"), pressed, 0.07)
    } else {
        0.0
    };
    let selected_target = selected.unwrap_or(false);
    let selected_t = if selected.is_some() {
        ctx.animate_bool_with_time(id.with("select_fade"), selected_target, 0.18)
    } else {
        0.0
    };

    let (fill, outline) = match emphasis {
        ButtonEmphasis::Normal => {
            let idle_fill = p.button_fill.lerp_to_gamma(p.accent_soft, selected_t);
            let hover_fill = p
                .button_hover
                .lerp_to_gamma(p.accent_soft.lerp_to_gamma(p.accent, 0.22), selected_t);
            let active_fill = p
                .button_active
                .lerp_to_gamma(p.accent_soft.lerp_to_gamma(p.accent, 0.38), selected_t);
            let idle_line = p.button_border.lerp_to_gamma(p.accent, selected_t);
            if enabled {
                let fill = idle_fill
                    .lerp_to_gamma(hover_fill, hover_t)
                    .lerp_to_gamma(active_fill, press_t);
                let line = idle_line
                    .lerp_to_gamma(p.accent, hover_t)
                    .lerp_to_gamma(p.accent.lerp_to_gamma(p.title, 0.30), press_t);
                (fill, line)
            } else {
                (
                    p.button_fill.gamma_multiply(0.72),
                    p.button_border.gamma_multiply(0.62),
                )
            }
        }
        ButtonEmphasis::Primary => {
            if enabled {
                let fill = p
                    .primary_fill
                    .lerp_to_gamma(p.primary_hover, hover_t)
                    .lerp_to_gamma(p.primary_active, press_t);
                let line = p
                    .primary_border
                    .lerp_to_gamma(p.accent, hover_t)
                    .lerp_to_gamma(egui::Color32::WHITE, press_t * 0.24);
                (fill, line)
            } else {
                (
                    p.primary_fill.gamma_multiply(0.42),
                    p.primary_border.gamma_multiply(0.60),
                )
            }
        }
        ButtonEmphasis::Danger => {
            if enabled {
                let fill = p
                    .danger_fill
                    .lerp_to_gamma(p.danger_hover, hover_t)
                    .lerp_to_gamma(p.danger_active, press_t);
                let line = p
                    .danger_border
                    .lerp_to_gamma(p.error, hover_t)
                    .lerp_to_gamma(egui::Color32::WHITE, press_t * 0.24);
                (fill, line)
            } else {
                (
                    p.danger_fill.gamma_multiply(0.42),
                    p.danger_border.gamma_multiply(0.60),
                )
            }
        }
    };

    ui.add_enabled(
        enabled,
        button
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, outline))
            .corner_radius(6),
    )
}

fn normal_button(
    ui: &mut egui::Ui,
    p: &Palette,
    enabled: bool,
    button: egui::Button<'_>,
) -> egui::Response {
    show_button(ui, p, enabled, None, ButtonEmphasis::Normal, button)
}

fn selectable_button(
    ui: &mut egui::Ui,
    p: &Palette,
    selected: bool,
    button: egui::Button<'_>,
) -> egui::Response {
    show_button(ui, p, true, Some(selected), ButtonEmphasis::Normal, button)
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

/// Creates the next free result folder for a multi-file run in `parent`. The
/// base name follows the interface language (for example `Sıxılmış fayllar`,
/// `Сжатые файлы` or `Squeezed files`), then `_1`, `_2`, ... on collisions.
fn create_result_subfolder(parent: &Path, language: Language) -> Result<PathBuf, String> {
    let base = language.result_subfolder_name();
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
                    return Err(language.err_no_free_folder_name().to_string());
                }
            }
            Err(error) => {
                return Err(language.err_cannot_create_folder(
                    &candidate.display().to_string(),
                    &error.to_string(),
                ));
            }
        }
    }
}

/// Returns the path shown in the status line after a run: the single output
/// file, or the folder that holds the outputs. No Explorer window is opened
/// automatically.
fn result_location(queue: &[QueueItem], created_folder: Option<PathBuf>) -> Option<PathBuf> {
    let outputs: Vec<PathBuf> = queue
        .iter()
        .filter(|item| item.state == ItemState::Done)
        .filter_map(|item| item.report.as_ref().map(|report| report.output.clone()))
        .collect();
    if outputs.is_empty() {
        if let Some(folder) = created_folder {
            let _ = std::fs::remove_dir(&folder);
        }
        return None;
    }
    if outputs.len() == 1 {
        return Some(outputs[0].clone());
    }
    if let Some(folder) = created_folder {
        return Some(folder);
    }
    outputs[0]
        .parent()
        .map(Path::to_path_buf)
        .or_else(|| Some(outputs[0].clone()))
}

struct Startup {
    files: Vec<PathBuf>,
    auto_start: bool,
}

/// A language-neutral status line entry, rendered in the current interface
/// language so switching languages immediately re-translates it.
#[derive(Clone)]
enum Status {
    Text(String),
    FilesAdded(usize),
    Unsupported {
        names: String,
        multiple: bool,
    },
    MissingFiles {
        multiple: bool,
    },
    AddFilesFirst,
    SelectExistingOutputDir,
    RunStarted {
        count: usize,
        target_mb: String,
        combined: bool,
    },
    CancellingCurrent,
    RunFailed(usize),
    RunBelowTarget(usize),
    RunSuccess(usize),
    RunCombined {
        total_bytes: u64,
        target_bytes: u64,
        reached: bool,
    },
    RunCancelled {
        done: usize,
        pending: usize,
    },
}

impl Status {
    fn render(&self, language: Language) -> String {
        match self {
            Status::Text(text) => text.clone(),
            Status::FilesAdded(count) => language.added_to_queue(*count),
            Status::Unsupported { names, multiple } => language.unsupported_file_types(
                names,
                &squeeze::SUPPORTED_EXTENSIONS.join(", "),
                *multiple,
            ),
            Status::MissingFiles { multiple } => language.missing_files(*multiple),
            Status::AddFilesFirst => language.add_files_first().to_string(),
            Status::SelectExistingOutputDir => language.select_existing_output_dir().to_string(),
            Status::RunStarted {
                count,
                target_mb,
                combined,
            } => {
                if *combined {
                    language.squeeze_started_combined(*count, target_mb)
                } else {
                    language.squeeze_started(*count, target_mb)
                }
            }
            Status::CancellingCurrent => language.cancelling_current().to_string(),
            Status::RunFailed(count) => language.failed_files(*count),
            Status::RunBelowTarget(count) => language.finished_below_target(*count),
            Status::RunSuccess(count) => language.finished_success(*count),
            Status::RunCombined {
                total_bytes,
                target_bytes,
                reached,
            } => {
                let total = squeeze::format_bytes(*total_bytes);
                let target = squeeze::format_bytes(*target_bytes);
                if *reached {
                    language.finished_combined_success(&total, &target)
                } else {
                    language.finished_combined_below_target(&total, &target)
                }
            }
            Status::RunCancelled { done, pending } => language.cancelled_status(*done, *pending),
        }
    }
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

/// Splits `total` bytes across `weights` proportionally, keeping the sum exact
/// and giving every entry at least one byte when `total` allows it.
fn proportional_budgets(weights: &[u64], total: u64) -> Vec<u64> {
    let count = weights.len();
    if count == 0 {
        return Vec::new();
    }
    let adjusted: Vec<u64> = weights.iter().map(|&weight| weight.max(1)).collect();
    let sum_weights: u128 = adjusted.iter().map(|&weight| weight as u128).sum();
    let total = total.max(1);
    let total_u = total as u128;
    let mut budgets = vec![0u64; count];
    let mut remainder_parts: Vec<(u128, usize)> = Vec::with_capacity(count);
    let mut used = 0u128;
    for (index, &weight) in adjusted.iter().enumerate() {
        let share = total_u * weight as u128;
        let floor = share / sum_weights;
        budgets[index] = floor as u64;
        used += floor;
        remainder_parts.push((share % sum_weights, index));
    }
    let mut remainder = total_u.saturating_sub(used) as u64;
    remainder_parts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (_, index) in remainder_parts {
        if remainder == 0 {
            break;
        }
        budgets[index] = budgets[index].saturating_add(1);
        remainder -= 1;
    }
    if total >= count as u64 {
        for index in 0..count {
            if budgets[index] == 0 {
                if let Some((donor, _)) = budgets
                    .iter()
                    .enumerate()
                    .filter(|(_, &value)| value > 1)
                    .max_by_key(|(_, &value)| value)
                {
                    budgets[donor] -= 1;
                    budgets[index] = 1;
                }
            }
        }
    } else {
        for budget in &mut budgets {
            *budget = 1;
        }
    }
    budgets
}

/// Computes the next budget round for the combined multi-file limit. Returns
/// `None` when the combined target is already met or cannot shrink further.
fn combined_next_budgets(
    budgets: &[u64],
    weights: &[u64],
    reports: &[Option<Result<squeeze::Report, String>>],
    target: u64,
) -> Option<Vec<u64>> {
    let mut total_output = 0u128;
    let mut fixed_output = 0u128;
    let mut flexible: Vec<usize> = Vec::new();
    for (index, report) in reports.iter().enumerate() {
        let Some(Ok(report)) = report else {
            continue;
        };
        total_output += report.output_bytes as u128;
        if report.output_bytes > budgets[index] {
            fixed_output += report.output_bytes as u128;
        } else {
            flexible.push(index);
        }
    }
    if total_output <= target as u128 || flexible.is_empty() {
        return None;
    }
    let fixed = fixed_output.min(u128::from(target)) as u64;
    let remaining = target.saturating_sub(fixed);
    let flex_weights: Vec<u64> = flexible
        .iter()
        .map(|&index| weights.get(index).copied().unwrap_or(1))
        .collect();
    let new_flex = if remaining < flexible.len() as u64 {
        vec![1u64; flexible.len()]
    } else {
        proportional_budgets(&flex_weights, remaining)
    };
    let mut next = budgets.to_vec();
    let mut changed = false;
    for (slot, &index) in flexible.iter().enumerate() {
        let budget = new_flex[slot].max(1);
        if next[index] != budget {
            next[index] = budget;
            changed = true;
        }
    }
    changed.then_some(next)
}

fn run_combined_queue(
    jobs: &[(usize, PathBuf)],
    output_dir: Option<&Path>,
    options: &squeeze::Options,
    target_bytes: u64,
    cancel_flag: &Arc<AtomicBool>,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
) -> bool {
    let weights: Vec<u64> = jobs
        .iter()
        .map(|(_, path)| {
            std::fs::metadata(path)
                .map(|meta| meta.len().max(1))
                .unwrap_or(1)
        })
        .collect();
    let mut budgets = proportional_budgets(&weights, target_bytes.max(1));
    let mut reports: Vec<Option<Result<squeeze::Report, String>>> = vec![None; jobs.len()];
    let mut last_budget: Vec<Option<u64>> = vec![None; jobs.len()];
    let max_rounds = jobs.len().saturating_add(4).max(4);
    for _ in 0..max_rounds {
        for index in 0..jobs.len() {
            if cancel_flag.load(Ordering::SeqCst) {
                return true;
            }
            if last_budget[index] == Some(budgets[index]) && reports[index].is_some() {
                continue;
            }
            if let Some(Ok(previous)) = reports[index].take() {
                let _ = std::fs::remove_file(&previous.output);
            }
            let (queue_index, path) = &jobs[index];
            let _ = tx.send(Msg::ItemStarted(*queue_index));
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
            let result = squeeze::squeeze_file_to_budget_with_progress(
                path,
                output_dir,
                options,
                budgets[index],
                &progress,
                &is_cancelled,
            );
            let cancelled = matches!(&result, Err(error) if squeeze::is_cancelled_error(error));
            if !cancelled {
                last_budget[index] = Some(budgets[index]);
            }
            reports[index] = Some(result.clone());
            let _ = tx.send(Msg::ItemDone(*queue_index, result));
            ctx.request_repaint();
            if cancelled {
                return true;
            }
        }
        match combined_next_budgets(&budgets, &weights, &reports, target_bytes) {
            Some(next) => budgets = next,
            None => break,
        }
    }
    false
}

struct FileSqueezerApp {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    logo: Option<egui::TextureHandle>,
    queue: Vec<QueueItem>,
    output_dir: String,
    target_mb: f64,
    png_conversion: squeeze::PngConversion,
    limit_mode: LimitMode,
    run_combined_target: Option<u64>,
    busy: bool,
    total: usize,
    finished: usize,
    current_fraction: f32,
    current_label: String,
    cancel_flag: Arc<AtomicBool>,
    taskbar_icon_applied: bool,
    theme: Theme,
    language: Language,
    zoom_percent: u32,
    settings_open: bool,
    settings_closing: bool,
    settings_rect: Option<egui::Rect>,
    settings_button_rect: Option<egui::Rect>,
    created_folder_after_run: Option<PathBuf>,
    status: Option<Status>,
    status_location: Option<PathBuf>,
    status_error: bool,
    status_warn: bool,
    update_release: Option<update::Release>,
    update_checking: bool,
    update_downloading: bool,
    update_note: Option<String>,
    update_note_error: bool,
    window_height: Option<f32>,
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
            style.spacing.button_padding = egui::vec2(8.0, 3.5);
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(10.0));
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
            style
                .text_styles
                .insert(egui::TextStyle::Heading, egui::FontId::proportional(19.0));
            style
                .text_styles
                .insert(egui::TextStyle::Monospace, egui::FontId::monospace(14.0));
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
            target_mb: settings.target_mb,
            png_conversion: settings.png_conversion,
            limit_mode: settings.limit_mode,
            run_combined_target: None,
            busy: false,
            total: 0,
            finished: 0,
            current_fraction: 0.0,
            current_label: String::new(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            taskbar_icon_applied: false,
            theme: settings.theme,
            language: settings.language,
            zoom_percent: settings.zoom_percent,
            settings_open: false,
            settings_closing: false,
            settings_rect: None,
            settings_button_rect: None,
            created_folder_after_run: None,
            status: None,
            status_location: None,
            status_error: false,
            status_warn: false,
            update_release: None,
            update_checking: false,
            update_downloading: false,
            update_note: None,
            update_note_error: false,
            window_height: None,
        };
        app.add_files(startup.files);
        if startup.auto_start {
            app.start_queue();
        }
        app.start_update_check();
        app
    }

    /// Match the native window height to its content: no empty space while
    /// idle, and extra room for the progress bar and per-file process lines
    /// while squeezing.
    fn fit_window_height(&mut self, ctx: &egui::Context, content_height: f32) {
        let current = ctx.input(|input| input.content_rect().size());
        // 20 pt is the CentralPanel inner margin (10 pt top and bottom).
        // `InnerSize` is in egui points and the window backend multiplies it
        // by the current pixels-per-point (native scale and zoom), so the
        // content height must not be scaled by the zoom factor here.
        // While the settings panel is visible, reserve enough height for it
        // (plus a small margin) so its lower selectors are never clipped; the
        // window returns to the compact content height after the panel fades.
        let settings_height = if self.settings_open || self.settings_closing {
            self.settings_rect.map_or(0.0, |rect| rect.height() + 24.0)
        } else {
            0.0
        };
        let fit = (content_height + 20.0)
            .max(settings_height)
            .clamp(320.0, 900.0);
        // While squeezing, only grow (or keep the current height) so the
        // progress area does not jump around as files move between states;
        // the window shrinks back to fit the result once the run finishes.
        let desired = if self.busy { fit.max(current.y) } else { fit };
        if (desired - current.y).abs() > 2.0 && self.window_height != Some(desired) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                current.x, desired,
            )));
            self.window_height = Some(desired);
        }
    }

    fn save_current_settings(&self) {
        save_settings(
            self.theme,
            self.language,
            self.zoom_percent,
            self.target_mb,
            self.png_conversion,
            self.limit_mode,
        );
    }

    fn set_status(&mut self, status: Option<Status>, error: bool, warn: bool) {
        self.status = status;
        self.status_location = None;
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
                progress_label: String::new(),
            });
            added += 1;
        }
        if added > 0 {
            if !self.busy {
                self.set_status(Some(Status::FilesAdded(added)), false, false);
            }
        }
        if !unsupported.is_empty() {
            let multiple = unsupported.len() > 1;
            self.set_status(
                Some(Status::Unsupported {
                    names: unsupported.join(", "),
                    multiple,
                }),
                true,
                false,
            );
        } else if missing > 0 && added == 0 {
            self.set_status(
                Some(Status::MissingFiles {
                    multiple: missing > 1,
                }),
                true,
                false,
            );
        }
    }

    fn choose_files(&mut self) {
        let language = self.language;
        let dialog = rfd::FileDialog::new()
            .set_title(language.choose_files_title())
            .add_filter(
                language.filter_office_pdf_images(),
                &[
                    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm",
                    "potx", "ppsx", "pdf", "png", "jpg", "jpeg",
                ],
            )
            .add_filter(language.filter_images(), &["png", "jpg", "jpeg"])
            .add_filter(language.filter_all_files(), &["*"]);
        if let Some(paths) = dialog.pick_files() {
            self.add_files(paths);
        }
    }

    fn choose_output_dir(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title(self.language.choose_output_dir_title());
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
            self.set_status(Some(Status::AddFilesFirst), true, false);
            return;
        }
        let explicit_output = {
            let text = self.output_dir.trim();
            if text.is_empty() {
                None
            } else {
                let dir = PathBuf::from(text);
                if !dir.is_dir() {
                    self.set_status(Some(Status::SelectExistingOutputDir), true, false);
                    return;
                }
                Some(dir)
            }
        };

        let combined_mode = self.limit_mode == LimitMode::Combined;
        let mut jobs: Vec<(usize, PathBuf)> = Vec::new();
        if !combined_mode {
            for (index, item) in self.queue.iter().enumerate() {
                if item.state == ItemState::Pending {
                    jobs.push((index, item.path.clone()));
                }
            }
        }
        if combined_mode || jobs.is_empty() {
            // Combined limit always squeezes the whole queue together, and a
            // fully finished queue runs again with fresh `_2`, `_3`, ... names.
            for item in &mut self.queue {
                item.state = ItemState::Pending;
                item.report = None;
                item.error = None;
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
                item.progress_label.clear();
            }
        }

        // When several files are squeezed without an explicit output folder,
        // collect them in a fresh "Sıxılmış fayllar" (then `_1`, `_2`, ...)
        // subfolder next to the sources. It is only shown in the status line.
        let mut created_folder: Option<PathBuf> = None;
        let output_dir = if let Some(dir) = explicit_output {
            Some(dir)
        } else if jobs.len() > 1 {
            let paths: Vec<&Path> = jobs.iter().map(|(_, path)| path.as_path()).collect();
            if let Some(parent) = common_parent(paths) {
                match create_result_subfolder(&parent, self.language) {
                    Ok(folder) => {
                        created_folder = Some(folder.clone());
                        Some(folder)
                    }
                    Err(error) => {
                        self.set_status(Some(Status::Text(error)), true, false);
                        return;
                    }
                }
            } else {
                None
            }
        } else {
            None
        };
        self.created_folder_after_run = created_folder;

        let options = squeeze::Options {
            target_mb: self.target_mb,
            language: self.language,
            png_conversion: self.png_conversion,
        };
        let combined_target = if combined_mode {
            Some(squeeze::target_bytes_for_mb(options.target_mb))
        } else {
            None
        };
        self.run_combined_target = combined_target;
        self.busy = true;
        self.total = jobs.len();
        self.finished = 0;
        self.current_fraction = 0.0;
        self.current_label = self.language.preparing().to_string();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = cancel_flag.clone();
        self.set_status(
            Some(Status::RunStarted {
                count: jobs.len(),
                target_mb: format!("{:.1}", options.target_mb),
                combined: combined_mode,
            }),
            false,
            false,
        );
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut stopped_early = false;
            if let Some(target_bytes) = combined_target {
                stopped_early = run_combined_queue(
                    &jobs,
                    output_dir.as_deref(),
                    &options,
                    target_bytes,
                    &cancel_flag,
                    &tx,
                    &ctx,
                );
            } else {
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
        self.current_label = self.language.cancelling().to_string();
        self.set_status(Some(Status::CancellingCurrent), false, true);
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
        let language = self.language;
        std::thread::spawn(move || {
            let result = update::check_latest(language);
            let _ = tx.send(Msg::UpdateChecked(result));
            ctx.request_repaint();
        });
    }

    fn start_update_download(&mut self, release: update::Release) {
        if self.update_downloading {
            return;
        }
        let Some(url) = release.download_url.clone() else {
            self.update_note = Some(self.language.update_missing_asset().to_string());
            self.update_note_error = true;
            return;
        };
        self.update_downloading = true;
        self.update_note = None;
        self.update_note_error = false;
        let dest = update::download_dir().join("FileSqueezer.exe");
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let language = self.language;
        std::thread::spawn(move || {
            let result = update::download(&url, &dest, language).map(|_| dest);
            let _ = tx.send(Msg::UpdateReady(result));
            ctx.request_repaint();
        });
    }

    fn finish_run_status(&mut self, failures: usize, below_target: usize, successes: usize) {
        if failures > 0 {
            self.set_status(Some(Status::RunFailed(failures)), true, false);
        } else if below_target > 0 {
            self.set_status(Some(Status::RunBelowTarget(below_target)), false, true);
        } else if successes > 0 {
            self.set_status(Some(Status::RunSuccess(successes)), false, false);
        }
    }

    /// Records the folder (or the single output file) for the status line so
    /// the user can see where the result went without opening Explorer.
    fn append_result_location(&mut self, shown: Option<PathBuf>) {
        if self.status.is_some() && shown.is_some() {
            self.status_location = shown;
        }
    }

    fn rendered_status(&self) -> Option<String> {
        let status = self.status.as_ref()?;
        let mut text = status.render(self.language);
        if let Some(location) = &self.status_location {
            let label = if location.is_dir() {
                self.language.folder_label()
            } else {
                self.language.result_label()
            };
            text.push(' ');
            text.push_str(
                &self
                    .language
                    .result_location(label, &location.display().to_string()),
            );
        }
        Some(text)
    }

    fn handle_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Msg::ItemStarted(index) => {
                    if let Some(item) = self.queue.get_mut(index) {
                        if matches!(item.state, ItemState::Done | ItemState::Failed) {
                            self.finished = self.finished.saturating_sub(1);
                        }
                        item.state = ItemState::Running;
                        item.report = None;
                        item.error = None;
                        item.progress_label = self.language.starting().to_string();
                        let name = item
                            .path
                            .file_name()
                            .map(|value| value.to_string_lossy().to_string())
                            .unwrap_or_else(|| item.path.display().to_string());
                        let position = self.finished + 1;
                        self.current_fraction = 0.0;
                        self.current_label = item.progress_label.clone();
                        let status = self
                            .language
                            .squeezing_progress(position, self.total, &name);
                        self.set_status(Some(Status::Text(status)), false, false);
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
                                item.progress_label.clear();
                            }
                            Err(error) if squeeze::is_cancelled_error(&error) => {
                                // The file stays queued so pressing "Sıx" again
                                // continues where the run stopped.
                                item.error = None;
                                item.state = ItemState::Pending;
                                item.report = None;
                                item.progress_label.clear();
                            }
                            Err(error) => {
                                item.error = Some(error);
                                item.state = ItemState::Failed;
                                item.report = None;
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
                    let created_folder = self.created_folder_after_run.take();
                    if cancelled {
                        let done = self
                            .queue
                            .iter()
                            .filter(|item| {
                                item.state == ItemState::Done || item.state == ItemState::Failed
                            })
                            .count();
                        let pending = self
                            .queue
                            .iter()
                            .filter(|item| item.state == ItemState::Pending)
                            .count();
                        let shown = result_location(&self.queue, created_folder);
                        self.set_status(Some(Status::RunCancelled { done, pending }), false, true);
                        self.append_result_location(shown);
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
                    let shown = result_location(&self.queue, created_folder);
                    if failures > 0 {
                        self.finish_run_status(failures, 0, successes);
                    } else if let Some(target_bytes) = self.run_combined_target {
                        if successes > 0 {
                            let total_bytes = self
                                .queue
                                .iter()
                                .filter(|item| item.state == ItemState::Done)
                                .filter_map(|item| item.report.as_ref())
                                .map(|report| report.output_bytes)
                                .sum::<u64>();
                            let reached = total_bytes <= target_bytes;
                            self.set_status(
                                Some(Status::RunCombined {
                                    total_bytes,
                                    target_bytes,
                                    reached,
                                }),
                                false,
                                !reached,
                            );
                        }
                    } else {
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
                        self.finish_run_status(0, below_target, successes);
                    }
                    self.append_result_location(shown);
                }
                Msg::UpdateChecked(result) => {
                    self.update_checking = false;
                    match result {
                        Ok(Some(release)) => self.update_release = Some(release),
                        Ok(None) => {}
                        Err(error) => {
                            self.update_note = Some(self.language.update_check_failed(&error));
                            self.update_note_error = true;
                        }
                    }
                }
                Msg::UpdateReady(result) => {
                    self.update_downloading = false;
                    match result {
                        Ok(path) => match update::apply_downloaded_update(&path, self.language) {
                            Ok(()) => {
                                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            Err(error) => {
                                self.update_note = Some(self.language.update_apply_failed(&error));
                                self.update_note_error = true;
                            }
                        },
                        Err(error) => {
                            self.update_note = Some(self.language.update_download_failed(&error));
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
        egui::Frame::new()
            .fill(p.card_fill)
            .stroke(egui::Stroke::new(1.0, p.card_border))
            .corner_radius(10)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (bar, _) =
                        ui.allocate_exact_size(egui::vec2(4.0, 18.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 2, p.accent);
                    ui.label(
                        egui::RichText::new(title)
                            .size(15.5)
                            .strong()
                            .color(p.accent),
                    );
                });
                ui.add_space(3.0);
                add(self, ui);
            });
    }

    /// Small, non-modal update notice shown at the bottom of the window.
    fn update_status_line(&mut self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        let language = self.language;
        if self.update_checking {
            ui.label(
                egui::RichText::new(language.checking_updates_line())
                    .small()
                    .color(p.accent),
            );
            return;
        }
        if let Some(note) = &self.update_note {
            let color = if self.update_note_error {
                p.error
            } else {
                p.text
            };
            ui.label(egui::RichText::new(note).small().color(color));
            return;
        }
        let Some(release) = self.update_release.clone() else {
            return;
        };
        let text_color = p.update_link;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(
                    language.new_version(&release.version, env!("CARGO_PKG_VERSION")),
                )
                .small()
                .color(text_color),
            );
            if self.update_downloading {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(
                    egui::RichText::new(language.downloading())
                        .small()
                        .color(text_color),
                );
            } else if show_button(
                ui,
                &p,
                true,
                None,
                ButtonEmphasis::Primary,
                egui::Button::new(
                    egui::RichText::new(language.update_button())
                        .small()
                        .strong()
                        .color(egui::Color32::WHITE),
                ),
            )
            .clicked()
            {
                self.start_update_download(release.clone());
            }
            if normal_button(
                ui,
                &p,
                true,
                egui::Button::new(
                    egui::RichText::new(language.dismiss())
                        .small()
                        .color(p.button_text),
                ),
            )
            .clicked()
            {
                self.update_release = None;
            }
            if normal_button(
                ui,
                &p,
                true,
                egui::Button::new(
                    egui::RichText::new(language.release_page())
                        .small()
                        .color(p.button_text),
                ),
            )
            .clicked()
            {
                open_url(&release.html_url);
            }
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        let language = self.language;
        let logo_id = self.logo.as_ref().map(|logo| logo.id());
        egui::Frame::new()
            .fill(p.hero_fill)
            .stroke(egui::Stroke::new(1.0, p.hero_border))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(logo_id) = logo_id {
                        ui.add(
                            egui::Image::new(egui::load::SizedTexture::new(
                                logo_id,
                                egui::vec2(39.0, 39.0),
                            ))
                            .fit_to_exact_size(egui::vec2(39.0, 39.0)),
                        );
                        ui.add_space(3.0);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("FileSqueezer")
                                    .size(22.0)
                                    .strong()
                                    .color(p.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let response = selectable_button(
                                        ui,
                                        &p,
                                        self.settings_open,
                                        egui::Button::new(
                                            egui::RichText::new(language.appearance())
                                                .strong()
                                                .color(if self.settings_open {
                                                    p.title
                                                } else {
                                                    p.accent
                                                }),
                                        ),
                                    )
                                    .on_hover_text(language.appearance_tooltip());
                                    self.settings_button_rect = Some(response.rect);
                                    if response.clicked() {
                                        self.toggle_settings();
                                    }
                                },
                            );
                        });
                        ui.label(
                            egui::RichText::new(language.header_description())
                                .small()
                                .color(p.weak_text),
                        );
                    });
                });
            });
        ui.add_space(5.0);
    }

    fn files_card(&mut self, ui: &mut egui::Ui) {
        let language = self.language;
        let supported = squeeze::SUPPORTED_EXTENSIONS.join(", ");
        let card_title = language.files_title();
        self.card(ui, card_title, |app, ui| {
            let language = app.language;
            let p = app.theme.palette();
            let combined_mode = app.run_combined_target.is_some();
            let combined_under = match app.run_combined_target {
                Some(target) => {
                    let total: u64 = app
                        .queue
                        .iter()
                        .filter(|item| item.state == ItemState::Done)
                        .filter_map(|item| item.report.as_ref())
                        .map(|report| report.output_bytes)
                        .sum();
                    total <= target
                }
                None => true,
            };
            ui.horizontal_wrapped(|ui| {
                if normal_button(
                    ui,
                    &p,
                    !app.busy,
                    egui::Button::new(
                        egui::RichText::new(language.add_files_button()).color(p.button_text),
                    ),
                )
                .clicked()
                {
                    app.choose_files();
                }
                if normal_button(
                    ui,
                    &p,
                    !app.busy && !app.queue.is_empty(),
                    egui::Button::new(
                        egui::RichText::new(language.clear_list()).color(p.button_text),
                    ),
                )
                .clicked()
                {
                    app.queue.clear();
                    app.set_status(None, false, false);
                }
                let pending = app
                    .queue
                    .iter()
                    .filter(|item| item.state == ItemState::Pending)
                    .count();
                if pending > 0 {
                    ui.label(
                        egui::RichText::new(language.pending_files(pending))
                            .small()
                            .color(p.weak_text),
                    );
                }
            });
            ui.label(
                egui::RichText::new(language.supported_formats(&supported))
                    .small()
                    .color(p.weak_text),
            );

            if app.queue.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(language.drop_hint()).weak());
                return;
            }

            ui.add_space(4.0);
            let mut show_file: Option<PathBuf> = None;
            let mut remove_index: Option<usize> = None;
            egui::ScrollArea::vertical()
                .id_salt("queue_scroll")
                .max_height(if app.busy { 220.0 } else { 150.0 })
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
                                        ItemState::Pending => (
                                            language.badge_pending(),
                                            ui.visuals().weak_text_color(),
                                        ),
                                        ItemState::Running => (language.badge_running(), p.running),
                                        ItemState::Done => {
                                            let reached = if combined_mode {
                                                combined_under
                                            } else {
                                                item.report
                                                    .as_ref()
                                                    .map(|report| report.under_target())
                                                    .unwrap_or(false)
                                            };
                                            if reached {
                                                (language.badge_done(), p.success)
                                            } else {
                                                (language.badge_max_squeezed(), p.warning)
                                            }
                                        }
                                        ItemState::Failed => (language.badge_failed(), p.error),
                                    };
                                    ui.label(egui::RichText::new(badge).strong().color(color));
                                    ui.label(egui::RichText::new(name).strong());
                                    if item.state == ItemState::Running {
                                        ui.add(egui::Spinner::new().size(15.0));
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if item.state == ItemState::Done {
                                                if normal_button(
                                                    ui,
                                                    &p,
                                                    true,
                                                    egui::Button::new(
                                                        egui::RichText::new(language.show_file())
                                                            .small()
                                                            .color(p.button_text),
                                                    ),
                                                )
                                                .clicked()
                                                {
                                                    show_file = Some(item.path.clone());
                                                }
                                            } else if item.state == ItemState::Pending && !app.busy
                                            {
                                                if normal_button(
                                                    ui,
                                                    &p,
                                                    true,
                                                    egui::Button::new(
                                                        egui::RichText::new(language.remove_file())
                                                            .small()
                                                            .color(p.button_text),
                                                    ),
                                                )
                                                .clicked()
                                                {
                                                    remove_index = Some(index);
                                                }
                                            }
                                        },
                                    );
                                });
                                match item.state {
                                    ItemState::Done => {
                                        if let Some(report) = &item.report {
                                            let reached = if combined_mode {
                                                combined_under
                                            } else {
                                                report.under_target()
                                            };
                                            let outcome = if reached {
                                                language.outcome_reached().to_string()
                                            } else {
                                                language.outcome_below_target().to_string()
                                            };
                                            let quality_label =
                                                if squeeze::extension(&report.output) == "png" {
                                                    language.png_reencoded().to_string()
                                                } else {
                                                    language.jpeg_quality(report.quality)
                                                };
                                            ui.label(
                                                egui::RichText::new(language.result_summary(
                                                    &squeeze::format_bytes(report.original_bytes),
                                                    &squeeze::format_bytes(report.output_bytes),
                                                    &format!("{:.1}", report.saved_percent()),
                                                    &outcome,
                                                    &quality_label,
                                                ))
                                                .small(),
                                            );
                                            if let Some(limit) = report.max_dimension {
                                                ui.label(
                                                    egui::RichText::new(
                                                        language.max_image_size(limit),
                                                    )
                                                    .small()
                                                    .weak(),
                                                );
                                            }
                                            ui.label(
                                                egui::RichText::new(language.output_path(
                                                    &report.output.display().to_string(),
                                                ))
                                                .small()
                                                .weak(),
                                            );
                                        }
                                    }
                                    ItemState::Failed => {
                                        let error = item
                                            .error
                                            .as_deref()
                                            .unwrap_or(language.unknown_error());
                                        ui.label(egui::RichText::new(error).small().color(p.error));
                                    }
                                    ItemState::Running => {
                                        let label = if item.progress_label.is_empty() {
                                            language.recompressing_images().to_string()
                                        } else {
                                            item.progress_label.clone()
                                        };
                                        ui.label(
                                            egui::RichText::new(label).small().color(p.running),
                                        );
                                    }
                                    ItemState::Pending => {
                                        ui.label(
                                            egui::RichText::new(item.path.display().to_string())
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
        let title = self.language.output_target_title();
        self.card(ui, title, |app, ui| {
            let language = app.language;
            let p = app.theme.palette();
            ui.horizontal(|ui| {
                ui.label(language.output_folder_label());
                let buttons = 235.0;
                let width = (ui.available_width() - buttons).max(80.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.output_dir)
                        .desired_width(width)
                        .hint_text(language.output_folder_hint()),
                );
                if normal_button(
                    ui,
                    &p,
                    !app.busy,
                    egui::Button::new(
                        egui::RichText::new(language.choose_folder()).color(p.button_text),
                    ),
                )
                .clicked()
                {
                    app.choose_output_dir();
                }
                if normal_button(
                    ui,
                    &p,
                    !app.busy && !app.output_dir.is_empty(),
                    egui::Button::new(
                        egui::RichText::new(language.same_folder()).color(p.button_text),
                    ),
                )
                .clicked()
                {
                    app.output_dir.clear();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(language.target_size_label());
                if ui
                    .add_enabled(
                        !app.busy,
                        egui::DragValue::new(&mut app.target_mb)
                            .range(0.1..=100.0)
                            .speed(0.1)
                            .suffix(" MB"),
                    )
                    .changed()
                {
                    app.save_current_settings();
                }
                ui.label(egui::RichText::new(language.output_naming_hint()).small());
            });
            ui.label(
                egui::RichText::new(language.quality_ladder_hint())
                    .small()
                    .weak(),
            );
            if app.limit_mode == LimitMode::Combined {
                ui.label(
                    egui::RichText::new(language.combined_limit_hint())
                        .small()
                        .weak(),
                );
            }
        });
    }

    /// Clicking anywhere outside the settings window (and outside its
    /// toggle button) dismisses the panel.
    fn close_settings_on_outside_click(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let pointer = ctx.input(|input| {
            if input.pointer.any_click() {
                input.pointer.interact_pos()
            } else {
                None
            }
        });
        let Some(pos) = pointer else {
            return;
        };
        if self.settings_rect.map_or(false, |rect| rect.contains(pos)) {
            return;
        }
        if self
            .settings_button_rect
            .map_or(false, |rect| rect.contains(pos))
        {
            return;
        }
        self.start_closing_settings();
    }

    fn start_closing_settings(&mut self) {
        if self.settings_open {
            self.settings_open = false;
            self.settings_closing = true;
        }
    }

    fn toggle_settings(&mut self) {
        if self.settings_open {
            self.start_closing_settings();
        } else {
            self.settings_open = true;
            self.settings_closing = false;
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open && !self.settings_closing {
            return;
        }
        let interactive = self.settings_open;
        // `Window::open(false)` keeps rendering the window while egui fades it
        // out over the normal animation time, matching the fade-in when it is
        // first shown.  We stop calling it once egui reports it fully faded.
        let mut window_open = interactive;
        let p = self.theme.palette();
        let language = self.language;
        let previous_zoom = self.zoom_percent;
        let mut close = false;
        let mut new_theme: Option<Theme> = None;
        let mut new_language: Option<Language> = None;
        let mut new_zoom: Option<u32> = None;
        let mut new_png_conversion: Option<squeeze::PngConversion> = None;
        let mut new_limit_mode: Option<LimitMode> = None;
        let busy = self.busy;
        let window_frame = egui::Frame::window(&ctx.global_style())
            .fill(p.card_fill)
            .stroke(egui::Stroke::new(1.0, p.accent_border))
            .corner_radius(10)
            .inner_margin(egui::Margin::same(12));
        let window = egui::Window::new(language.settings_title())
            .id(egui::Id::unique("filesqueezer-settings-window"))
            .open(&mut window_open)
            .fade_out(true)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(window_frame)
            .default_width(320.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(language.settings_title())
                            .size(18.0)
                            .strong()
                            .color(p.accent),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if normal_button(
                            ui,
                            &p,
                            true,
                            egui::Button::new(
                                egui::RichText::new(language.close())
                                    .small()
                                    .color(p.button_text),
                            ),
                        )
                        .clicked()
                            && interactive
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(language.language_section())
                        .strong()
                        .color(p.accent),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for candidate in Language::ALL {
                        let selected = self.language == candidate;
                        if show_button(
                            ui,
                            &p,
                            !busy,
                            Some(selected),
                            ButtonEmphasis::Normal,
                            egui::Button::new(
                                egui::RichText::new(candidate.native_name())
                                    .strong()
                                    .color(if selected { p.title } else { p.button_text }),
                            ),
                        )
                        .clicked()
                            && interactive
                        {
                            self.language = candidate;
                            new_language = Some(candidate);
                        }
                    }
                });
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(language.theme_section())
                        .strong()
                        .color(p.accent),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for theme in Theme::ALL {
                        let selected = self.theme == theme;
                        if show_button(
                            ui,
                            &p,
                            true,
                            Some(selected),
                            ButtonEmphasis::Normal,
                            egui::Button::new(
                                egui::RichText::new(theme.label(language))
                                    .strong()
                                    .color(if selected { p.title } else { p.button_text }),
                            ),
                        )
                        .clicked()
                            && interactive
                        {
                            self.theme = theme;
                            new_theme = Some(theme);
                        }
                    }
                });
                ui.label(
                    egui::RichText::new(self.theme.description(language))
                        .small()
                        .color(p.weak_text),
                );
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(language.interface_scale_section())
                        .strong()
                        .color(p.accent),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for percent in ZOOM_PERCENTS {
                        let selected = self.zoom_percent == percent;
                        let label = format!("{percent}%");
                        if selectable_button(
                            ui,
                            &p,
                            selected,
                            egui::Button::new(egui::RichText::new(label).color(if selected {
                                p.title
                            } else {
                                p.button_text
                            })),
                        )
                        .clicked()
                            && interactive
                        {
                            self.zoom_percent = percent;
                            new_zoom = Some(percent);
                        }
                    }
                });
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(language.png_section())
                        .strong()
                        .color(p.accent),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for mode in [
                        squeeze::PngConversion::Auto,
                        squeeze::PngConversion::Always,
                        squeeze::PngConversion::Keep,
                    ] {
                        let selected = self.png_conversion == mode;
                        if show_button(
                            ui,
                            &p,
                            !busy,
                            Some(selected),
                            ButtonEmphasis::Normal,
                            egui::Button::new(
                                egui::RichText::new(png_mode_label(mode, language))
                                    .strong()
                                    .color(if selected { p.title } else { p.button_text }),
                            ),
                        )
                        .clicked()
                            && interactive
                        {
                            self.png_conversion = mode;
                            new_png_conversion = Some(mode);
                        }
                    }
                });
                ui.label(
                    egui::RichText::new(png_mode_description(self.png_conversion, language))
                        .small()
                        .color(p.weak_text),
                );
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(language.limit_mode_section())
                        .strong()
                        .color(p.accent),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for mode in LimitMode::ALL {
                        let selected = self.limit_mode == mode;
                        if show_button(
                            ui,
                            &p,
                            !busy,
                            Some(selected),
                            ButtonEmphasis::Normal,
                            egui::Button::new(
                                egui::RichText::new(mode.label(language))
                                    .strong()
                                    .color(if selected { p.title } else { p.button_text }),
                            ),
                        )
                        .clicked()
                            && interactive
                        {
                            self.limit_mode = mode;
                            new_limit_mode = Some(mode);
                        }
                    }
                });
                ui.label(
                    egui::RichText::new(self.limit_mode.description(language))
                        .small()
                        .color(p.weak_text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(language.settings_saved_note())
                        .small()
                        .color(p.weak_text),
                );
            });
        match &window {
            Some(inner) => self.settings_rect = Some(inner.response.rect),
            None if self.settings_closing && !self.settings_open => {
                self.settings_closing = false;
                self.settings_rect = None;
            }
            None => {}
        }
        if close {
            self.start_closing_settings();
        }
        if let Some(language) = new_language {
            self.language = language;
            self.save_current_settings();
            ctx.request_repaint();
        }
        if let Some(theme) = new_theme {
            apply_theme(ctx, theme);
            self.save_current_settings();
            ctx.request_repaint();
        }
        if let Some(percent) = new_zoom {
            let old = previous_zoom.max(1);
            if percent != old {
                // Scale the native window together with the UI so zooming out
                // crops the empty space instead of leaving the window huge.
                // The zoom factor takes effect on the next pass, so
                // ViewportCommand::InnerSize is converted with the old zoom;
                // multiply by the ratio to get the new physical size.
                let current = ctx.input(|input| input.content_rect().size());
                let ratio = percent as f32 / old as f32;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                    (current * ratio).max(egui::vec2(1.0, 1.0)),
                ));
            }
            self.zoom_percent = percent;
            ctx.set_zoom_factor(percent as f32 / 100.0);
            self.save_current_settings();
            ctx.request_repaint();
        }
        if let Some(mode) = new_png_conversion {
            self.png_conversion = mode;
            self.save_current_settings();
            ctx.request_repaint();
        }
        if let Some(mode) = new_limit_mode {
            self.limit_mode = mode;
            self.save_current_settings();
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
        self.close_settings_on_outside_click(&ctx);
        self.handle_messages();
        self.handle_dropped_files(&ctx);

        if self.busy || self.update_checking || self.update_downloading {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        let p = self.theme.palette();
        let language = self.language;
        let bg = p.bg;
        let mut content_height = 0.0;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical()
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
                                language.squeezing_action()
                            } else if self
                                .queue
                                .iter()
                                .any(|item| item.state == ItemState::Pending)
                            {
                                language.squeeze_action()
                            } else if self.queue.is_empty() {
                                language.squeeze_action()
                            } else {
                                language.squeeze_again()
                            };
                            let button = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(15.5)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .min_size(egui::vec2(155.0, 36.0));
                            if show_button(
                                ui,
                                &p,
                                !self.busy,
                                None,
                                ButtonEmphasis::Primary,
                                button,
                            )
                            .clicked()
                            {
                                self.start_queue();
                            }

                            let cancel_requested = self.cancel_flag.load(Ordering::SeqCst);
                            let cancel_enabled = self.busy && !cancel_requested;
                            let cancel_label = if cancel_requested {
                                language.cancelling()
                            } else {
                                language.cancel_all()
                            };
                            let cancel_button = egui::Button::new(
                                egui::RichText::new(cancel_label)
                                    .size(15.5)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .min_size(egui::vec2(175.0, 36.0));
                            if show_button(
                                ui,
                                &p,
                                cancel_enabled,
                                None,
                                ButtonEmphasis::Danger,
                                cancel_button,
                            )
                            .clicked()
                            {
                                self.cancel_all();
                            }
                            if self.busy && !cancel_requested {
                                ui.add(egui::Spinner::new().color(p.accent));
                            }
                        });

                        if self.busy {
                            let total = self.total.max(1) as f32;
                            let overall = ((self.finished as f32 + self.current_fraction) / total)
                                .clamp(0.0, 1.0);
                            let cancelling = self.cancel_flag.load(Ordering::SeqCst);
                            let bar_text = if cancelling {
                                language.cancelling().to_string()
                            } else if self.current_label.is_empty() {
                                language.squeezing_action().to_string()
                            } else {
                                format!(
                                    "{}  ({}/{})",
                                    self.current_label,
                                    (self.finished + 1).min(self.total),
                                    self.total
                                )
                            };
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&bar_text).small().color(p.title));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}%",
                                                (overall * 100.0).round() as u32
                                            ))
                                            .small()
                                            .strong()
                                            .color(p.accent),
                                        );
                                    },
                                );
                            });
                            ui.add_space(2.0);
                            ui.add(
                                egui::ProgressBar::new(overall)
                                    .animate(!cancelling)
                                    .fill(p.accent)
                                    .desired_height(15.0),
                            );
                        }

                        if let Some(status) = self.rendered_status() {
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
                            ui.label(egui::RichText::new(status).color(color));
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
                                    if normal_button(
                                        ui,
                                        &p,
                                        !self.update_checking,
                                        egui::Button::new(
                                            egui::RichText::new(if self.update_checking {
                                                language.checking_updates_button()
                                            } else {
                                                language.check_for_updates()
                                            })
                                            .small()
                                            .color(p.button_text),
                                        ),
                                    )
                                    .clicked()
                                    {
                                        self.start_update_check();
                                    }
                                    if normal_button(
                                        ui,
                                        &p,
                                        true,
                                        egui::Button::new(
                                            egui::RichText::new("GitHub")
                                                .small()
                                                .color(p.button_text),
                                        ),
                                    )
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
                content_height = scroll.content_size.y;
            });

        self.settings_window(&ctx);
        self.fit_window_height(&ctx, content_height);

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
                language.drop_overlay(),
                egui::FontId::proportional(27.0),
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
    let settings = load_settings();
    let zoom = settings.zoom_percent as f32 / 100.0;
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([640.0 * zoom, 520.0 * zoom])
        .with_min_inner_size([500.0 * zoom, 320.0 * zoom])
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
        let first = create_result_subfolder(&dir, Language::Azerbaijani).unwrap();
        let second = create_result_subfolder(&dir, Language::Azerbaijani).unwrap();
        let third = create_result_subfolder(&dir, Language::Azerbaijani).unwrap();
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
    fn subfolder_names_follow_the_selected_language() {
        let dir = temp_dir("subfolder-languages");
        let russian = create_result_subfolder(&dir, Language::Russian).unwrap();
        let russian_next = create_result_subfolder(&dir, Language::Russian).unwrap();
        let english = create_result_subfolder(&dir, Language::English).unwrap();
        let english_next = create_result_subfolder(&dir, Language::English).unwrap();
        assert_eq!(
            russian.file_name().unwrap().to_string_lossy(),
            "Сжатые файлы"
        );
        assert_eq!(
            russian_next.file_name().unwrap().to_string_lossy(),
            "Сжатые файлы_1"
        );
        assert_eq!(
            english.file_name().unwrap().to_string_lossy(),
            "Squeezed files"
        );
        assert_eq!(
            english_next.file_name().unwrap().to_string_lossy(),
            "Squeezed files_1"
        );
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
            language: Language::Russian,
            zoom_percent: 110,
            target_mb: 2.5,
            png_conversion: squeeze::PngConversion::Keep,
            limit_mode: LimitMode::Combined,
            version: SETTINGS_VERSION,
        };
        let text = serde_json::to_string(&settings).unwrap();
        let parsed: PersistedSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.theme, Theme::Midnight);
        assert_eq!(parsed.language, Language::Russian);
        assert_eq!(parsed.zoom_percent, 110);
        assert_eq!(parsed.target_mb, 2.5);
        assert_eq!(parsed.png_conversion, squeeze::PngConversion::Keep);
        assert_eq!(parsed.limit_mode, LimitMode::Combined);
        assert_eq!(parsed.version, 4);
        assert_eq!(
            Theme::ALL.map(|theme| theme.label(Language::Azerbaijani)),
            ["İşıqlı", "Qaranlıq", "Gecə yarısı"]
        );
        assert_eq!(
            Theme::ALL.map(|theme| theme.label(Language::English)),
            ["Light", "Dark", "Midnight"]
        );
        assert_eq!(
            Theme::ALL.map(|theme| theme.label(Language::Russian)),
            ["Светлая", "Тёмная", "Полночь"]
        );
        let old: PersistedSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(old.zoom_percent, 100);
        assert_eq!(old.language, Language::Azerbaijani);
        assert_eq!(old.target_mb, default_target_mb());
        assert_eq!(old.png_conversion, squeeze::PngConversion::Auto);
        assert_eq!(old.limit_mode, LimitMode::PerFile);
        let old_v1: PersistedSettings =
            serde_json::from_str(r#"{"theme":"midnight","zoom_percent":125,"version":1}"#).unwrap();
        assert_eq!(old_v1.theme, Theme::Midnight);
        assert_eq!(old_v1.zoom_percent, 125);
        assert_eq!(old_v1.language, Language::Azerbaijani);
        assert_eq!(old_v1.target_mb, default_target_mb());
        assert_eq!(old_v1.png_conversion, squeeze::PngConversion::Auto);
        assert_eq!(old_v1.limit_mode, LimitMode::PerFile);
        let old_v2 =
            parse_settings(r#"{"theme":"light","language":"en","zoom_percent":90,"version":2}"#);
        assert_eq!(old_v2.language, Language::English);
        assert_eq!(old_v2.target_mb, default_target_mb());
        assert_eq!(old_v2.png_conversion, squeeze::PngConversion::Auto);
        assert_eq!(old_v2.limit_mode, LimitMode::PerFile);
        let bom = "\u{feff}{\"theme\":\"midnight\",\"language\":\"ru\",\"zoom_percent\":125,\"target_mb\":3.5,\"version\":3}";
        let with_bom = parse_settings(bom);
        assert_eq!(with_bom.theme, Theme::Midnight);
        assert_eq!(with_bom.language, Language::Russian);
        assert_eq!(with_bom.zoom_percent, 125);
        assert_eq!(with_bom.target_mb, 3.5);
        assert_eq!(with_bom.png_conversion, squeeze::PngConversion::Auto);
        assert_eq!(with_bom.limit_mode, LimitMode::PerFile);
        let v4 = parse_settings(
            r#"{"theme":"light","language":"en","zoom_percent":100,"target_mb":5.0,"png_conversion":"always","limit_mode":"combined","version":4}"#,
        );
        assert_eq!(v4.png_conversion, squeeze::PngConversion::Always);
        assert_eq!(v4.limit_mode, LimitMode::Combined);
        // The Explorer command reads "language":"xx" from the JSON text; new
        // fields must keep the compact language entry intact.
        assert!(text.contains("\"language\":\"ru\""));
        assert_eq!(v4.language, Language::English);
        let invalid = parse_settings("{\"zoom_percent\":999,\"target_mb\":500}");
        assert_eq!(invalid.zoom_percent, 100);
        assert_eq!(invalid.target_mb, default_target_mb());
        let partly_invalid = parse_settings(
            r#"{"theme":"midnight","language":"ru","zoom_percent":125,"target_mb":2.5,"png_conversion":"bogus","limit_mode":"bogus","version":4}"#,
        );
        assert_eq!(partly_invalid.theme, Theme::Midnight);
        assert_eq!(partly_invalid.language, Language::Russian);
        assert_eq!(partly_invalid.zoom_percent, 125);
        assert_eq!(partly_invalid.target_mb, 2.5);
        assert_eq!(partly_invalid.png_conversion, squeeze::PngConversion::Auto);
        assert_eq!(partly_invalid.limit_mode, LimitMode::PerFile);
        let not_json = parse_settings("not json at all");
        assert_eq!(not_json.language, Language::Azerbaijani);
        assert_eq!(not_json.limit_mode, LimitMode::PerFile);
        assert_eq!(not_json.png_conversion, squeeze::PngConversion::Auto);
        let midnight = Theme::Midnight.palette();
        assert!(midnight.bg.r() < 20 && midnight.bg.b() > midnight.bg.r());
    }

    #[test]
    fn palettes_are_tinted_and_framed() {
        let light = Theme::Light.palette();
        let dark = Theme::Dark.palette();
        let midnight = Theme::Midnight.palette();
        for palette in [light, dark, midnight] {
            assert!(palette.accent != palette.button_fill);
            assert!(palette.button_border != palette.card_fill);
            assert!(palette.hero_border != palette.hero_fill);
            assert!(palette.accent_soft != palette.card_fill);
        }
        assert!(light.bg.b() > light.bg.r());
        assert!(dark.card_fill.b() > dark.card_fill.r());
        assert!(midnight.card_fill.b() > midnight.card_fill.r());
        assert!(midnight.selection.r() > dark.selection.r());
        assert!(midnight.primary_fill.b() > midnight.primary_fill.r());
        assert!(Theme::Light != Theme::Dark && Theme::Dark != Theme::Midnight);
    }

    #[test]
    fn zoom_change_scales_window_proportionally() {
        let current = egui::vec2(640.0, 620.0);
        let resized = current * (90.0 / 100.0);
        assert_eq!(resized, egui::vec2(576.0, 558.0));
        let back = resized * (100.0 / 90.0);
        assert!((back.x - 640.0).abs() < 0.01);
        assert!((back.y - 620.0).abs() < 0.01);
    }

    #[test]
    fn proportional_budgets_keep_exact_total_and_minimums() {
        let budgets = proportional_budgets(&[100, 300, 600], 1000);
        assert_eq!(budgets, vec![100, 300, 600]);
        let uneven = proportional_budgets(&[1, 1, 1], 100);
        assert_eq!(uneven.iter().sum::<u64>(), 100);
        assert!(uneven.iter().all(|&value| value >= 1));
        let tiny = proportional_budgets(&[1000, 1, 1], 10);
        assert_eq!(tiny.iter().sum::<u64>(), 10);
        assert!(tiny.iter().all(|&value| value >= 1));
        let fewer_than_files = proportional_budgets(&[1, 2, 3], 2);
        assert!(fewer_than_files.iter().all(|&value| value == 1));
    }

    #[test]
    fn combined_budgets_rebalance_to_cover_unreachable_files() {
        let weights = vec![1_000_000u64, 1_000_000, 1_000_000];
        let budgets = vec![2_000_000u64, 2_000_000, 2_000_000];
        let report = |bytes: u64| squeeze::Report {
            input: PathBuf::from("in"),
            output: PathBuf::from("out"),
            original_bytes: 10_000_000,
            output_bytes: bytes,
            target_bytes: 0,
            images_seen: 1,
            images_changed: 1,
            quality: 92,
            max_dimension: None,
        };
        // The first file could not get below 3 MB (over its 2 MB budget), so
        // the other two must share the remaining 3 MB (about 1.5 MB each).
        let reports = vec![
            Some(Ok(report(3_000_000))),
            Some(Ok(report(1_800_000))),
            Some(Ok(report(1_800_000))),
        ];
        let next = combined_next_budgets(&budgets, &weights, &reports, 6_000_000).unwrap();
        assert_eq!(next[0], budgets[0]);
        assert!(next[1] < budgets[1] && next[2] < budgets[2]);
        assert!(next[1] + next[2] <= 3_000_000);
        let met = vec![
            Some(Ok(report(1_000_000))),
            Some(Ok(report(1_500_000))),
            Some(Ok(report(1_500_000))),
        ];
        assert!(combined_next_budgets(&budgets, &weights, &met, 6_000_000).is_none());
    }

    #[test]
    fn combined_queue_meets_the_total_target_across_files() {
        use image::ImageEncoder;
        let dir = temp_dir("combined-queue");
        let mut paths = Vec::new();
        for (index, name) in ["a.png", "b.png"].into_iter().enumerate() {
            let path = dir.join(name);
            let mut image = image::RgbImage::new(420, 320);
            let mut state = 0x1357_9bdfu32 ^ (index as u32 * 97);
            for (x, y, pixel) in image.enumerate_pixels_mut() {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (state >> 16) as u8;
                *pixel = image::Rgb([
                    noise.wrapping_add(x as u8),
                    noise.wrapping_add(y as u8),
                    noise.wrapping_add((x ^ y) as u8),
                ]);
            }
            let mut bytes = Vec::new();
            image::codecs::png::PngEncoder::new(&mut bytes)
                .write_image(image.as_raw(), 420, 320, image::ExtendedColorType::Rgb8)
                .unwrap();
            std::fs::write(&path, &bytes).unwrap();
            paths.push(path);
        }
        let jobs: Vec<(usize, PathBuf)> = paths
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, path)| (index, path))
            .collect();
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let ctx = egui::Context::default();
        let options = squeeze::Options::default();
        let target = 140_000u64;
        let cancelled = run_combined_queue(&jobs, Some(&dir), &options, target, &cancel, &tx, &ctx);
        assert!(!cancelled);
        let mut reports: Vec<Option<squeeze::Report>> = vec![None; jobs.len()];
        while let Ok(message) = rx.try_recv() {
            match message {
                Msg::ItemDone(index, Ok(report)) => reports[index] = Some(report),
                Msg::ItemDone(index, Err(error)) => {
                    panic!("combined item {index} failed: {error}")
                }
                _ => {}
            }
        }
        let reports: Vec<squeeze::Report> = reports
            .into_iter()
            .map(|report| report.expect("every combined item finishes"))
            .collect();
        let total: u64 = reports.iter().map(|report| report.output_bytes).sum();
        assert!(total <= target, "combined result {total} exceeds {target}");
        for report in &reports {
            assert!(report.output.is_file());
            assert_eq!(
                std::fs::metadata(&report.output).unwrap().len(),
                report.output_bytes
            );
        }
        // Only the two originals and the two final outputs remain; every
        // intermediate result from an earlier allocation round was replaced.
        let entries = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(entries, 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn localized_new_settings_strings_exist_in_all_languages() {
        for language in Language::ALL {
            for text in [
                language.png_section(),
                language.png_mode_auto(),
                language.png_mode_always(),
                language.png_mode_keep(),
                language.png_mode_auto_description(),
                language.png_mode_always_description(),
                language.png_mode_keep_description(),
                language.limit_mode_section(),
                language.limit_mode_per_file(),
                language.limit_mode_combined(),
                language.limit_mode_per_file_description(),
                language.limit_mode_combined_description(),
                language.combined_limit_hint(),
            ] {
                assert!(!text.trim().is_empty());
            }
            for mode in LimitMode::ALL {
                assert!(!mode.label(language).is_empty());
                assert!(!mode.description(language).is_empty());
            }
            assert!(!language.squeeze_started_combined(2, "5.0").is_empty());
            assert!(!language
                .finished_combined_success("4.50 MB", "5.00 MB")
                .is_empty());
            assert!(!language
                .finished_combined_below_target("6.00 MB", "5.00 MB")
                .is_empty());
        }
        assert!(Language::Azerbaijani
            .squeeze_started_combined(3, "5.0")
            .contains("birlikdə"));
        assert!(Language::Russian
            .squeeze_started_combined(3, "5.0")
            .contains("общего"));
        assert!(Language::English
            .finished_combined_success("4.50 MB", "5.00 MB")
            .contains("combined"));
    }
}
