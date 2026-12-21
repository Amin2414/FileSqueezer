//! FileSqueezer - shrink Office and PDF files under a size limit by
//! recompressing the pictures already inside them. The original file is never
//! modified; a new `*_squeezed` copy is written next to it.

#![windows_subsystem = "windows"]

mod squeeze;
mod update;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;

enum Msg {
    SqueezeDone(Result<squeeze::Report, String>),
    UpdateChecked(Result<Option<update::Release>, String>),
    UpdateReady(Result<PathBuf, String>),
}

struct FileSqueezerApp {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    input: String,
    output_dir: String,
    target_mb: f64,
    allow_resize: bool,
    busy: bool,
    status: String,
    status_error: bool,
    report: Option<squeeze::Report>,
    update_release: Option<update::Release>,
    update_checking: bool,
    update_downloading: bool,
    update_note: Option<String>,
    update_note_error: bool,
}

impl FileSqueezerApp {
    fn new(cc: &eframe::CreationContext<'_>, startup_file: Option<PathBuf>) -> Self {
        install_segoe_ui_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        cc.egui_ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
        });
        update::cleanup_downloads();
        let (tx, rx) = channel();
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            input: String::new(),
            output_dir: String::new(),
            target_mb: squeeze::DEFAULT_TARGET_MB,
            allow_resize: false,
            busy: false,
            status: String::new(),
            status_error: false,
            report: None,
            update_release: None,
            update_checking: false,
            update_downloading: false,
            update_note: None,
            update_note_error: false,
        };
        if let Some(path) = startup_file {
            app.set_input(path);
        }
        app.start_update_check();
        app
    }

    fn set_input(&mut self, path: PathBuf) {
        self.input = path.to_string_lossy().to_string();
        self.report = None;
        self.status_error = false;
        if squeeze::is_supported(&path) {
            self.status = format!(
                "Sıxmağa hazırdır: {}. Faylın orijinalı dəyişdirilmir, yanında *_squeezed nüsxəsi yaradılacaq.",
                path.display()
            );
        } else {
            self.status_error = true;
            self.status = format!(
                "Dəstəklənməyən fayl növü. Dəstəklənənlər: {}",
                squeeze::SUPPORTED_EXTENSIONS.join(", ")
            );
        }
    }

    fn choose_input(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Sıxılacaq faylı seçin")
            .add_filter(
                "Office və PDF",
                &[
                    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm",
                    "potx", "ppsx", "pdf",
                ],
            )
            .add_filter("Bütün fayllar", &["*"]);
        if let Some(path) = dialog.pick_file() {
            self.set_input(path);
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

    fn run_squeeze(&mut self) {
        if self.busy {
            return;
        }
        let input = PathBuf::from(self.input.trim());
        if !input.is_file() {
            self.status_error = true;
            self.status = "Əvvəlcə mövcud Office və ya PDF faylı seçin.".to_string();
            return;
        }
        if !squeeze::is_supported(&input) {
            self.status_error = true;
            self.status = format!(
                "Dəstəklənməyən fayl növü .{}. Dəstəklənənlər: {}",
                squeeze::extension(&input),
                squeeze::SUPPORTED_EXTENSIONS.join(", ")
            );
            return;
        }
        let output_dir = {
            let text = self.output_dir.trim();
            if text.is_empty() {
                None
            } else {
                let dir = PathBuf::from(text);
                if !dir.is_dir() {
                    self.status_error = true;
                    self.status = "Mövcud çıxış qovluğu seçin.".to_string();
                    return;
                }
                Some(dir)
            }
        };
        let options = squeeze::Options {
            target_mb: self.target_mb,
            allow_resize: self.allow_resize,
        };
        self.busy = true;
        self.status_error = false;
        self.report = None;
        self.status = format!(
            "{} faylı {} MB hədəfinə sıxılır...",
            input.display(),
            format!("{:.1}", options.target_mb)
        );
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = squeeze::squeeze_file(&input, output_dir.as_deref(), &options);
            let _ = tx.send(Msg::SqueezeDone(result));
            ctx.request_repaint();
        });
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

    fn handle_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Msg::SqueezeDone(result) => {
                    self.busy = false;
                    match result {
                        Ok(report) => {
                            let under = report.under_target();
                            self.report = Some(report);
                            self.status_error = !under;
                            self.status = if under {
                                "Sıxma tamamlandı, hədəfə çatıldı.".to_string()
                            } else {
                                "Sıxma tamamlandı, lakin hədəf ölçüyə çatılmadı. Daha böyük şəkillərin ölçüsünü kiçiltməyi yoxlayın.".to_string()
                            };
                        }
                        Err(error) => {
                            self.status_error = true;
                            self.status = format!("Xəta: {}", error);
                        }
                    }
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
        if let Some(path) = dropped.into_iter().next() {
            self.set_input(path);
        }
    }

    fn card(&mut self, ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let dark = ui.visuals().dark_mode;
        let (fill, border) = if dark {
            (
                egui::Color32::from_rgb(34, 37, 43),
                egui::Color32::from_rgb(62, 67, 76),
            )
        } else {
            (egui::Color32::WHITE, egui::Color32::from_rgb(214, 220, 228))
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(title).size(16.0).strong());
                ui.add_space(4.0);
                add(self, ui);
            });
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let Some(release) = self.update_release.clone() else {
            return;
        };
        let dark = ui.visuals().dark_mode;
        let (fill, border, text) = if dark {
            (
                egui::Color32::from_rgb(25, 48, 68),
                egui::Color32::from_rgb(54, 100, 140),
                egui::Color32::from_rgb(180, 220, 250),
            )
        } else {
            (
                egui::Color32::from_rgb(232, 244, 255),
                egui::Color32::from_rgb(140, 185, 225),
                egui::Color32::from_rgb(20, 70, 120),
            )
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Yeni versiya v{} mövcuddur (hazırkı: v{}).",
                            release.version,
                            env!("CARGO_PKG_VERSION")
                        ))
                        .strong()
                        .color(text),
                    );
                    if self.update_downloading {
                        ui.add(egui::Spinner::new());
                        ui.label(egui::RichText::new("Yüklənir...").color(text));
                    } else {
                        let button = egui::Button::new(
                            egui::RichText::new("Yenilə")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(0, 125, 82));
                        if ui.add(button).clicked() {
                            self.start_update_download(release.clone());
                        }
                    }
                    if ui.button("Burax").clicked() {
                        self.update_release = None;
                    }
                    if ui.button("Release səhifəsi").clicked() {
                        open_url(&release.html_url);
                    }
                });
            });
        ui.add_space(8.0);
    }

    fn input_card(&mut self, ui: &mut egui::Ui) {
        let supported = squeeze::SUPPORTED_EXTENSIONS.join(", ");
        self.card(ui, "Giriş faylı", |app, ui| {
            ui.horizontal(|ui| {
                ui.label("Fayl:");
                let width = (ui.available_width() - 205.0).max(120.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.input)
                        .desired_width(width)
                        .hint_text("Office/PDF faylı seçin və ya bura sürüşdürün"),
                );
                if ui
                    .add_enabled(!app.busy, egui::Button::new("Fayl seç..."))
                    .clicked()
                {
                    app.choose_input();
                }
                if ui
                    .add_enabled(
                        !app.busy && (!app.input.is_empty() || app.report.is_some()),
                        egui::Button::new("Təmizlə"),
                    )
                    .clicked()
                {
                    app.input.clear();
                    app.report = None;
                    app.status.clear();
                    app.status_error = false;
                }
            });
            ui.label(
                egui::RichText::new(format!("Dəstəklənən formatlar: {}", supported))
                    .small()
                    .weak(),
            );
        });
    }

    fn output_card(&mut self, ui: &mut egui::Ui) {
        self.card(ui, "Çıxış və hədəf", |app, ui| {
            ui.horizontal(|ui| {
                ui.label("Çıxış qovluğu:");
                let width = (ui.available_width() - 250.0).max(120.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.output_dir)
                        .desired_width(width)
                        .hint_text("giriş faylının yanı"),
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
                ui.label("Sıxıcı nəticə hədəfə sığana qədər JPEG keyfiyyətini aşağı salır.");
            });
            ui.add_enabled(
                !app.busy,
                egui::Checkbox::new(
                    &mut app.allow_resize,
                    "Keyfiyyət çatmadıqda çox böyük şəkillərin ölçüsünü kiçilt",
                ),
            );
        });
    }

    fn result_card(&self, ui: &mut egui::Ui) {
        let Some(report) = self.report.clone() else {
            return;
        };
        let reached = report.under_target();
        let accent = if reached {
            egui::Color32::from_rgb(0, 140, 80)
        } else {
            egui::Color32::from_rgb(190, 90, 0)
        };
        let title = if reached {
            "Hədəfə çatıldı"
        } else {
            "Hədəfə çatılmadı"
        };
        let dark = ui.visuals().dark_mode;
        let (fill, border) = if dark {
            (
                egui::Color32::from_rgb(34, 37, 43),
                egui::Color32::from_rgb(62, 67, 76),
            )
        } else {
            (egui::Color32::WHITE, egui::Color32::from_rgb(214, 220, 228))
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(title).size(16.0).strong().color(accent));
                ui.add_space(4.0);
                ui.label(format!(
                    "Əvvəlki: {}    Nəticə: {}    Hədəf: {}",
                    squeeze::format_bytes(report.original_bytes),
                    squeeze::format_bytes(report.output_bytes),
                    squeeze::format_bytes(report.target_bytes)
                ));
                ui.label(format!(
                    "Qənaət: {} ({}%)    Yenidən sıxılmış şəkillər: {} / {}",
                    squeeze::format_bytes(report.saved_bytes()),
                    format!("{:.1}", report.saved_percent()),
                    report.images_changed,
                    report.images_seen
                ));
                let quality = format!("JPEG keyfiyyəti: {}", report.quality);
                match report.max_dimension {
                    Some(limit) => {
                        ui.label(format!("{}, maks. ölçü: {} px", quality, limit));
                    }
                    None => {
                        ui.label(quality);
                    }
                }
                ui.label(format!("Çıxış faylı: {}", report.output.display()));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Faylı göstər").clicked() {
                        open_in_explorer(&report.output, true);
                    }
                    if let Some(parent) = report.output.parent() {
                        if ui.button("Qovluğu aç").clicked() {
                            open_in_explorer(parent, false);
                        }
                    }
                });
            });
    }
}

impl eframe::App for FileSqueezerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_messages();
        self.handle_dropped_files(&ctx);

        if self.busy || self.update_checking || self.update_downloading {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        let dark = ui.visuals().dark_mode;
        let bg = if dark {
            egui::Color32::from_rgb(24, 26, 30)
        } else {
            egui::Color32::from_rgb(243, 246, 250)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::same(18)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("FileSqueezer")
                                .size(28.0)
                                .strong()
                                .color(if dark {
                                    egui::Color32::from_rgb(230, 235, 242)
                                } else {
                                    egui::Color32::from_rgb(24, 34, 48)
                                }),
                        );
                        ui.label(
                            "Office (.xlsx, .docx, .pptx) və PDF fayllarını ölçü limitindən aşağı sıxır. \
                             Vərəqlər, slaydlar, mətn, düsturlar, səhifələr və şəkillər faylda qalır; \
                             orijinal fayl heç vaxt dəyişdirilmir, yanında *_squeezed nüsxəsi yazılır.",
                        );
                        ui.add_space(8.0);

                        self.update_banner(ui);

                        if let Some(note) = &self.update_note {
                            let color = if self.update_note_error {
                                egui::Color32::from_rgb(190, 60, 50)
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.label(egui::RichText::new(note).color(color));
                            ui.add_space(6.0);
                        }

                        self.input_card(ui);
                        ui.add_space(8.0);
                        self.output_card(ui);
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            let label = if self.busy {
                                "Sıxılır..."
                            } else {
                                "Faylı sıx"
                            };
                            let button = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(16.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(if self.busy {
                                egui::Color32::from_gray(130)
                            } else {
                                egui::Color32::from_rgb(0, 125, 82)
                            })
                            .min_size(egui::vec2(180.0, 42.0));
                            if ui.add_enabled(!self.busy, button).clicked() {
                                self.run_squeeze();
                            }
                            if self.busy {
                                ui.add(egui::Spinner::new());
                            }
                            if !self.status.is_empty() {
                                let color = if self.status_error {
                                    egui::Color32::from_rgb(190, 60, 50)
                                } else if self.busy {
                                    ui.visuals().weak_text_color()
                                } else {
                                    egui::Color32::from_rgb(0, 130, 78)
                                };
                                ui.label(egui::RichText::new(&self.status).color(color));
                            }
                        });

                        if self.report.is_some() {
                            ui.add_space(10.0);
                            self.result_card(ui);
                        }

                        ui.add_space(14.0);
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
                    });
            });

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
                "Faylı buraxın",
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

fn main() -> eframe::Result<()> {
    let startup_file: Option<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|path| path.is_file());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 700.0])
            .with_min_inner_size([680.0, 560.0])
            .with_title("FileSqueezer"),
        ..Default::default()
    };
    eframe::run_native(
        "FileSqueezer",
        options,
        Box::new(move |cc| Ok(Box::new(FileSqueezerApp::new(cc, startup_file.clone())))),
    )
}
