//! User-facing text for every supported interface language.
//!
//! Azerbaijani is the default and fallback language. All strings are chosen
//! through methods on [`Language`] so the whole interface (status line,
//! progress, errors, dialogs and result folder names) follows the saved
//! language.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "az")]
    Azerbaijani,
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "en")]
    English,
}

macro_rules! tr {
    ($language:expr, $az:expr, $ru:expr, $en:expr) => {
        match $language {
            Language::Azerbaijani => $az,
            Language::Russian => $ru,
            Language::English => $en,
        }
    };
}

fn ru_files(count: usize) -> &'static str {
    let mod10 = count % 10;
    let mod100 = count % 100;
    if mod10 == 1 && mod100 != 11 {
        "файл"
    } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
        "файла"
    } else {
        "файлов"
    }
}

fn ru_files_genitive(count: usize) -> &'static str {
    let mod10 = count % 10;
    let mod100 = count % 100;
    if mod10 == 1 && mod100 != 11 {
        "файла"
    } else {
        "файлов"
    }
}

fn en_files(count: usize) -> String {
    if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    }
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Azerbaijani, Language::Russian, Language::English];

    /// Language name shown on its own selector button, in that language.
    pub fn native_name(self) -> &'static str {
        tr!(self, "Azərbaycanca", "Русский", "English")
    }

    /// Name of the subfolder created for a multi-file run, in this language.
    pub fn result_subfolder_name(self) -> &'static str {
        tr!(self, "Sıxılmış fayllar", "Сжатые файлы", "Squeezed files")
    }

    // ---- Theme -----------------------------------------------------------------

    pub fn theme_light(self) -> &'static str {
        tr!(self, "İşıqlı", "Светлая", "Light")
    }

    pub fn theme_dark(self) -> &'static str {
        tr!(self, "Qaranlıq", "Тёмная", "Dark")
    }

    pub fn theme_midnight(self) -> &'static str {
        tr!(self, "Gecə yarısı", "Полночь", "Midnight")
    }

    pub fn theme_light_description(self) -> &'static str {
        tr!(
            self,
            "Açıq, mavi tintli gündəlik görünüş.",
            "Светлая повседневная тема с голубым оттенком.",
            "Bright everyday look with a blue tint."
        )
    }

    pub fn theme_dark_description(self) -> &'static str {
        tr!(
            self,
            "Tünd göy-slate, mavi vurğulu görünüş.",
            "Тёмная сине-графитовая тема с голубыми акцентами.",
            "Deep blue-slate look with blue accents."
        )
    }

    pub fn theme_midnight_description(self) -> &'static str {
        tr!(
            self,
            "Dərin tünd indigo-bənövşəyi gecə yarısı mövzusu.",
            "Глубокая тёмная тема «Полночь» в индиго-фиолетовых тонах.",
            "A deep dark indigo-violet midnight theme."
        )
    }

    // ---- Dialogs ---------------------------------------------------------------

    pub fn choose_files_title(self) -> &'static str {
        tr!(
            self,
            "Sıxılacaq faylları seçin",
            "Выберите файлы для сжатия",
            "Select files to squeeze"
        )
    }

    pub fn filter_office_pdf_images(self) -> &'static str {
        tr!(
            self,
            "Office, PDF və şəkillər",
            "Office, PDF и изображения",
            "Office, PDF and images"
        )
    }

    pub fn filter_images(self) -> &'static str {
        tr!(self, "Şəkillər", "Изображения", "Images")
    }

    pub fn filter_all_files(self) -> &'static str {
        tr!(self, "Bütün fayllar", "Все файлы", "All files")
    }

    pub fn choose_output_dir_title(self) -> &'static str {
        tr!(
            self,
            "Çıxış qovluğunu seçin",
            "Выберите папку для сохранения",
            "Select the output folder"
        )
    }

    // ---- Queue and status line -------------------------------------------------

    pub fn added_to_queue(self, count: usize) -> String {
        match self {
            Language::Azerbaijani => {
                format!("{count} fayl növbəyə əlavə edildi. Sıxmaq üçün \"Sıx\" düyməsini basın.")
            }
            Language::Russian => format!(
                "Добавлено в очередь: {count} {}. Нажмите «Сжать», чтобы начать.",
                ru_files(count)
            ),
            Language::English => format!(
                "{} added to the queue. Press \"Squeeze\" to start.",
                en_files(count)
            ),
        }
    }

    pub fn unsupported_file_types(self, names: &str, supported: &str, multiple: bool) -> String {
        match self {
            Language::Azerbaijani => {
                if multiple {
                    format!("Dəstəklənməyən fayl növləri: {names}. Dəstəklənənlər: {supported}")
                } else {
                    format!("Dəstəklənməyən fayl növü: {names}. Dəstəklənənlər: {supported}")
                }
            }
            Language::Russian => {
                if multiple {
                    format!("Неподдерживаемые типы файлов: {names}. Поддерживаются: {supported}")
                } else {
                    format!("Неподдерживаемый тип файла: {names}. Поддерживаются: {supported}")
                }
            }
            Language::English => {
                if multiple {
                    format!("Unsupported file types: {names}. Supported: {supported}")
                } else {
                    format!("Unsupported file type: {names}. Supported: {supported}")
                }
            }
        }
    }

    pub fn missing_files(self, multiple: bool) -> String {
        match self {
            Language::Azerbaijani => {
                if multiple {
                    "Seçilmiş fayllar tapılmadı.".to_string()
                } else {
                    "Seçilmiş fayl tapılmadı.".to_string()
                }
            }
            Language::Russian => {
                if multiple {
                    "Выбранные файлы не найдены.".to_string()
                } else {
                    "Выбранный файл не найден.".to_string()
                }
            }
            Language::English => {
                if multiple {
                    "The selected files were not found.".to_string()
                } else {
                    "The selected file was not found.".to_string()
                }
            }
        }
    }

    pub fn add_files_first(self) -> &'static str {
        tr!(
            self,
            "Əvvəlcə Office, PDF və ya şəkil faylı əlavə edin.",
            "Сначала добавьте файл Office, PDF или изображение.",
            "Add an Office, PDF or image file first."
        )
    }

    pub fn select_existing_output_dir(self) -> &'static str {
        tr!(
            self,
            "Mövcud çıxış qovluğu seçin.",
            "Выберите существующую папку для сохранения.",
            "Select an existing output folder."
        )
    }

    pub fn preparing(self) -> &'static str {
        tr!(self, "Hazırlanır...", "Подготовка...", "Preparing...")
    }

    pub fn squeeze_started(self, count: usize, target_mb: &str) -> String {
        match self {
            Language::Azerbaijani => {
                format!("{count} fayl {target_mb} MB hədəfinə sıxılır...")
            }
            Language::Russian => format!(
                "Выполняется сжатие файлов до целевого размера {target_mb} МБ (всего: {count})..."
            ),
            Language::English => format!(
                "Squeezing {} toward the {target_mb} MB target...",
                en_files(count)
            ),
        }
    }

    pub fn squeeze_started_combined(self, count: usize, target_mb: &str) -> String {
        match self {
            Language::Azerbaijani => {
                format!("{count} fayl birlikdə {target_mb} MB ümumi hədəfə sıxılır...")
            }
            Language::Russian => format!(
                "Выполняется сжатие файлов до общего целевого размера {target_mb} МБ (всего: {count})..."
            ),
            Language::English => format!(
                "Squeezing {} toward the combined {target_mb} MB target...",
                en_files(count)
            ),
        }
    }

    pub fn finished_combined_success(self, total: &str, target: &str) -> String {
        tr!(
            self,
            "Sıxma tamamlandı. Nəticələrin ümumi ölçüsü {total} — {target} hədəfinə sığır.",
            "Сжатие завершено. Общий размер результатов — {total}, что укладывается в целевой размер {target}.",
            "Squeezing finished. The combined result is {total}, within the {target} target."
        )
        .replace("{total}", total)
        .replace("{target}", target)
    }

    pub fn finished_combined_below_target(self, total: &str, target: &str) -> String {
        tr!(
            self,
            "Sıxma tamamlandı. Nəticələrin ümumi ölçüsü {total}; {target} hədəfinə çatmaq mümkün olmadı, mümkün olan ən kiçik nəticələr yazıldı.",
            "Сжатие завершено. Общий размер результатов — {total}; достичь целевого размера {target} не удалось, сохранены наименьшие возможные результаты.",
            "Squeezing finished. The combined result is {total}; the {target} target could not be reached, so the smallest possible results were saved."
        )
        .replace("{total}", total)
        .replace("{target}", target)
    }

    pub fn cancelling(self) -> &'static str {
        tr!(self, "Ləğv edilir...", "Отмена...", "Cancelling...")
    }

    pub fn cancelling_current(self) -> &'static str {
        tr!(
            self,
            "Ləğv edilir, cari fayl dayandırılır...",
            "Отмена: текущий файл останавливается...",
            "Cancelling; stopping the current file..."
        )
    }

    pub fn starting(self) -> &'static str {
        tr!(self, "Başlanır...", "Запуск...", "Starting...")
    }

    pub fn squeezing_progress(self, position: usize, total: usize, name: &str) -> String {
        match self {
            Language::Azerbaijani => format!("Sıxılır ({position}/{total}): {name}"),
            Language::Russian => format!("Сжатие ({position}/{total}): {name}"),
            Language::English => format!("Squeezing ({position}/{total}): {name}"),
        }
    }

    pub fn failed_files(self, count: usize) -> String {
        match self {
            Language::Azerbaijani => {
                format!("{count} fayl sıxılmadı. Xəta səbəbləri siyahıda göstərilib.")
            }
            Language::Russian => format!(
                "Не удалось сжать: {count} {}. Причины ошибок указаны в списке.",
                ru_files(count)
            ),
            Language::English => format!(
                "{} could not be squeezed. See the list for error details.",
                en_files(count)
            ),
        }
    }

    pub fn finished_below_target(self, count: usize) -> String {
        match self {
            Language::Azerbaijani => format!(
                "Sıxma tamamlandı. {count} faylda hədəfə çatmaq mümkün olmadı; mümkün olan ən kiçik nəticə yazıldı."
            ),
            Language::Russian => format!(
                "Сжатие завершено. Для {count} {} целевой размер недостижим; сохранён наименьший возможный результат.",
                ru_files_genitive(count)
            ),
            Language::English => format!(
                "Squeezing finished. The target could not be reached for {}; the smallest possible result was saved.",
                en_files(count)
            ),
        }
    }

    pub fn finished_success(self, count: usize) -> String {
        match self {
            Language::Azerbaijani => {
                format!("Sıxma tamamlandı. {count} fayl hədəf ölçüsünə çatdı.")
            }
            Language::Russian => format!(
                "Сжатие завершено. Целевой размер достигнут для {count} {}.",
                ru_files_genitive(count)
            ),
            Language::English => format!(
                "Squeezing finished. {} reached the target size.",
                en_files(count)
            ),
        }
    }

    pub fn cancelled_status(self, done: usize, pending: usize) -> String {
        if done == 0 {
            match self {
                Language::Azerbaijani => {
                    format!("Sıxma ləğv edildi. {pending} fayl növbədə qaldı.")
                }
                Language::Russian => {
                    if pending == 1 {
                        "Сжатие отменено. В очереди остался 1 файл.".to_string()
                    } else {
                        format!(
                            "Сжатие отменено. В очереди осталось: {pending} {}.",
                            ru_files(pending)
                        )
                    }
                }
                Language::English => {
                    if pending == 1 {
                        "Squeezing was cancelled. 1 file remains in the queue.".to_string()
                    } else {
                        format!("Squeezing was cancelled. {pending} files remain in the queue.")
                    }
                }
            }
        } else {
            match self {
                Language::Azerbaijani => format!(
                    "Sıxma ləğv edildi. {done} fayl tamamlandı, {pending} fayl növbədə qaldı."
                ),
                Language::Russian => format!(
                    "Сжатие отменено. Завершено: {done} {}, осталось в очереди: {pending} {}.",
                    ru_files(done),
                    ru_files(pending)
                ),
                Language::English => format!(
                    "Squeezing was cancelled. {} completed, {} remaining in the queue.",
                    en_files(done),
                    en_files(pending)
                ),
            }
        }
    }

    pub fn folder_label(self) -> &'static str {
        tr!(self, "Qovluq", "Папка", "Folder")
    }

    pub fn result_label(self) -> &'static str {
        tr!(self, "Nəticə", "Результат", "Result")
    }

    pub fn result_location(self, label: &str, path: &str) -> String {
        format!("{label}: {path}")
    }

    // ---- Files card ------------------------------------------------------------

    pub fn files_title(self) -> &'static str {
        tr!(self, "Fayllar", "Файлы", "Files")
    }

    pub fn add_files_button(self) -> &'static str {
        tr!(
            self,
            "Fayl əlavə et...",
            "Добавить файлы...",
            "Add files..."
        )
    }

    pub fn clear_list(self) -> &'static str {
        tr!(self, "Siyahını təmizlə", "Очистить список", "Clear list")
    }

    pub fn pending_files(self, count: usize) -> String {
        match self {
            Language::Azerbaijani => format!("{count} gözləyən fayl"),
            Language::Russian => format!("В ожидании: {count} {}.", ru_files(count)),
            Language::English => format!("{} waiting", en_files(count)),
        }
    }

    pub fn supported_formats(self, supported: &str) -> String {
        tr!(
            self,
            "Dəstəklənən formatlar: {}",
            "Поддерживаемые форматы: {}",
            "Supported formats: {}"
        )
        .replace("{}", supported)
    }

    pub fn drop_hint(self) -> &'static str {
        tr!(
            self,
            "Faylları bu pəncərəyə sürüşdürüb buraxın və ya \"Fayl əlavə et...\" düyməsini basın.",
            "Перетащите файлы в это окно или нажмите «Добавить файлы...».",
            "Drag and drop files into this window, or click \"Add files...\"."
        )
    }

    pub fn badge_pending(self) -> &'static str {
        tr!(self, "Gözləyir", "Ожидает", "Waiting")
    }

    pub fn badge_running(self) -> &'static str {
        tr!(self, "Sıxılır...", "Сжатие...", "Squeezing...")
    }

    pub fn badge_done(self) -> &'static str {
        tr!(self, "Hazır", "Готово", "Done")
    }

    pub fn badge_max_squeezed(self) -> &'static str {
        tr!(
            self,
            "Maksimum sıxıldı",
            "Максимально сжато",
            "Fully squeezed"
        )
    }

    pub fn badge_failed(self) -> &'static str {
        tr!(self, "Xəta", "Ошибка", "Error")
    }

    pub fn show_file(self) -> &'static str {
        tr!(self, "Faylı göstər", "Показать файл", "Show file")
    }

    pub fn remove_file(self) -> &'static str {
        tr!(self, "Sil", "Удалить", "Remove")
    }

    pub fn outcome_reached(self) -> &'static str {
        tr!(
            self,
            "hədəfə çatdı",
            "целевой размер достигнут",
            "target reached"
        )
    }

    pub fn outcome_below_target(self) -> &'static str {
        tr!(
            self,
            "hədəfə çatmadı, maksimum sıxıldı",
            "целевой размер не достигнут, достигнуто максимальное сжатие",
            "target not reached, squeezed as much as possible"
        )
    }

    pub fn png_reencoded(self) -> &'static str {
        tr!(
            self,
            "PNG itkisiz yenidən kodlandı",
            "PNG перекодирован без потерь",
            "PNG re-encoded losslessly"
        )
    }

    pub fn jpeg_quality(self, quality: u8) -> String {
        tr!(
            self,
            "JPEG keyfiyyəti {}",
            "Качество JPEG: {}",
            "JPEG quality {}"
        )
        .replace("{}", &quality.to_string())
    }

    pub fn result_summary(
        self,
        original: &str,
        output: &str,
        saved_percent: &str,
        outcome: &str,
        quality: &str,
    ) -> String {
        match self {
            Language::Azerbaijani => {
                format!("{original} → {output} ({saved_percent}% azalma) · {outcome} · {quality}")
            }
            Language::Russian => format!(
                "{original} → {output} (уменьшение на {saved_percent}%) · {outcome} · {quality}"
            ),
            Language::English => {
                format!("{original} → {output} ({saved_percent}% smaller) · {outcome} · {quality}")
            }
        }
    }

    pub fn max_image_size(self, limit: u32) -> String {
        tr!(
            self,
            "Şəkillərin maks. ölçüsü: {} px",
            "Максимальный размер изображений: {} px",
            "Max. image size: {} px"
        )
        .replace("{}", &limit.to_string())
    }

    pub fn output_path(self, path: &str) -> String {
        tr!(self, "Çıxış: {}", "Результат: {}", "Output: {}").replace("{}", path)
    }

    pub fn unknown_error(self) -> &'static str {
        tr!(self, "Naməlum xəta", "Неизвестная ошибка", "Unknown error")
    }

    pub fn recompressing_images(self) -> &'static str {
        tr!(
            self,
            "Şəkillər yenidən sıxılır...",
            "Повторное сжатие изображений...",
            "Recompressing images..."
        )
    }

    // ---- Output card -----------------------------------------------------------

    pub fn output_target_title(self) -> &'static str {
        tr!(
            self,
            "Çıxış və hədəf",
            "Сохранение и целевой размер",
            "Output and target"
        )
    }

    pub fn output_folder_label(self) -> &'static str {
        tr!(
            self,
            "Çıxış qovluğu:",
            "Папка сохранения:",
            "Output folder:"
        )
    }

    pub fn output_folder_hint(self) -> &'static str {
        tr!(
            self,
            "boşdursa: bir fayl yanında, bir neçəsi \"Sıxılmış fayllar\" qovluğunda",
            "если пусто: рядом с одним файлом, для нескольких — в папке «Сжатые файлы»",
            "if empty: next to a single file, in a \"Squeezed files\" folder for several"
        )
    }

    pub fn choose_folder(self) -> &'static str {
        tr!(
            self,
            "Qovluq seç...",
            "Выбрать папку...",
            "Choose folder..."
        )
    }

    pub fn same_folder(self) -> &'static str {
        tr!(self, "Eyni qovluq", "Та же папка", "Same folder")
    }

    pub fn target_size_label(self) -> &'static str {
        tr!(self, "Hədəf ölçüsü:", "Целевой размер:", "Target size:")
    }

    pub fn output_naming_hint(self) -> &'static str {
        tr!(
            self,
            "Çıxış faylı həmişə <ad>_1, <ad>_2, ... adı ilə yazılır.",
            "Выходной файл всегда записывается как <имя>_1, <имя>_2, ...",
            "The output file is always written as <name>_1, <name>_2, ..."
        )
    }

    pub fn quality_ladder_hint(self) -> &'static str {
        tr!(
            self,
            "JPEG keyfiyyəti (92 → 16) və şəkil ölçüsü (2400 → 180 px) avtomatik azaldılır; hədəf mümkün olmasa ən kiçik nəticə yazılır.",
            "Качество JPEG (92 → 16) и размер изображений (2400 → 180 px) уменьшаются автоматически; если целевой размер недостижим, сохраняется наименьший результат.",
            "JPEG quality (92 → 16) and image dimensions (2400 → 180 px) are reduced automatically; if the target cannot be reached, the smallest result is saved."
        )
    }

    pub fn combined_limit_hint(self) -> &'static str {
        tr!(
            self,
            "Bütün faylların nəticələri birlikdə göstərilən həcm həddinə sıxılır.",
            "Результаты всех файлов вместе сжимаются до указанного лимита объёма.",
            "All files' results are squeezed together to fit the selected volume limit."
        )
    }

    // ---- Header, main actions and settings -------------------------------------

    pub fn appearance(self) -> &'static str {
        tr!(self, "Ayarlar", "Настройки", "Settings")
    }

    pub fn appearance_tooltip(self) -> &'static str {
        tr!(
            self,
            "Mövzu, dil, miqyas, PNG və həcm limiti ayarları",
            "Настройки темы, языка, масштаба, PNG и лимита объёма",
            "Theme, language, scale, PNG and volume limit settings"
        )
    }

    pub fn header_description(self) -> &'static str {
        tr!(
            self,
            "Office (.xlsx, .docx, .pptx), PDF və şəkil (.png, .jpg, .jpeg) fayllarını ölçü limitinə sıxır. Vərəqlər, slaydlar, mətn, düsturlar, səhifələr və şəkillər qalır; orijinal dəyişmir, yanında <ad>_1.<uzantı>, _2, ... yazılır.",
            "Сжимает файлы Office (.xlsx, .docx, .pptx), PDF и изображения (.png, .jpg, .jpeg) до заданного размера. Листы, слайды, текст, формулы, страницы и изображения сохраняются; оригинал не изменяется, а рядом записывается <имя>_1.<расширение>, _2, ...",
            "Squeezes Office (.xlsx, .docx, .pptx), PDF and image (.png, .jpg, .jpeg) files under a size limit. Sheets, slides, text, formulas, pages and images are preserved; the original stays untouched, and <name>_1.<ext>, _2, ... is written next to it."
        )
    }

    pub fn squeeze_action(self) -> &'static str {
        tr!(self, "Sıx", "Сжать", "Squeeze")
    }

    pub fn squeeze_again(self) -> &'static str {
        tr!(self, "Yenidən sıx", "Сжать снова", "Squeeze again")
    }

    pub fn squeezing_action(self) -> &'static str {
        tr!(self, "Sıxılır...", "Сжатие...", "Squeezing...")
    }

    pub fn cancel_all(self) -> &'static str {
        tr!(self, "Hamısını ləğv et", "Отменить всё", "Cancel all")
    }

    pub fn settings_title(self) -> &'static str {
        tr!(self, "Ayarlar", "Настройки", "Settings")
    }

    pub fn close(self) -> &'static str {
        tr!(self, "Bağla", "Закрыть", "Close")
    }

    pub fn theme_section(self) -> &'static str {
        tr!(self, "Mövzu", "Тема", "Theme")
    }

    pub fn language_section(self) -> &'static str {
        tr!(self, "Dil", "Язык", "Language")
    }

    pub fn interface_scale_section(self) -> &'static str {
        tr!(
            self,
            "İnterfeys ölçüsü",
            "Масштаб интерфейса",
            "Interface scale"
        )
    }

    pub fn png_section(self) -> &'static str {
        tr!(self, "PNG şəkilləri", "Изображения PNG", "PNG images")
    }

    pub fn png_mode_auto(self) -> &'static str {
        tr!(self, "Avtomatik", "Автоматически", "Automatic")
    }

    pub fn png_mode_always(self) -> &'static str {
        tr!(self, "Həmişə JPEG", "Всегда JPEG", "Always JPEG")
    }

    pub fn png_mode_keep(self) -> &'static str {
        tr!(self, "PNG saxla", "Сохранять PNG", "Keep PNG")
    }

    pub fn png_mode_auto_description(self) -> &'static str {
        tr!(
            self,
            "Limitə çatmaq üçün lazım olduqda şəffaf olmayan PNG/BMP şəkilləri JPEG-ə çevrilir; mümkün olduqda orijinal PNG keyfiyyəti saxlanılır.",
            "Если для достижения лимита это необходимо, непрозрачные изображения PNG/BMP переводятся в JPEG; когда возможно, исходное качество PNG сохраняется.",
            "Opaque PNG/BMP pictures are converted to JPEG when needed to reach the limit; the original PNG quality is kept whenever possible."
        )
    }

    pub fn png_mode_always_description(self) -> &'static str {
        tr!(
            self,
            "Şəffaf olmayan PNG/BMP şəkilləri kiçilirsə, həmişə JPEG-ə çevrilir.",
            "Непрозрачные изображения PNG/BMP всегда переводятся в JPEG, если это уменьшает размер.",
            "Opaque PNG/BMP pictures are always converted to JPEG when that makes them smaller."
        )
    }

    pub fn png_mode_keep_description(self) -> &'static str {
        tr!(
            self,
            "PNG/BMP şəkilləri JPEG-ə çevrilmir; yalnız itkisiz sıxılır və lazım gələrsə ölçüsü kiçildilir.",
            "Изображения PNG/BMP не переводятся в JPEG; они только сжимаются без потерь и при необходимости уменьшаются.",
            "PNG/BMP pictures are never converted to JPEG; they are only recompressed losslessly and resized when needed."
        )
    }

    pub fn limit_mode_section(self) -> &'static str {
        tr!(self, "Həcm limiti", "Лимит объёма", "Volume limit")
    }

    pub fn limit_mode_per_file(self) -> &'static str {
        tr!(
            self,
            "Hər fayl ayrıca",
            "Каждый файл отдельно",
            "Each file separately"
        )
    }

    pub fn limit_mode_combined(self) -> &'static str {
        tr!(
            self,
            "Bütün fayllar birlikdə",
            "Все файлы вместе",
            "All files combined"
        )
    }

    pub fn limit_mode_per_file_description(self) -> &'static str {
        tr!(
            self,
            "Hər fayl özü hədəf ölçüsünə qədər sıxılır.",
            "Каждый файл сжимается до целевого размера отдельно.",
            "Each file is squeezed to the target on its own."
        )
    }

    pub fn limit_mode_combined_description(self) -> &'static str {
        tr!(
            self,
            "Bütün seçilmiş faylların nəticələrinin ümumi ölçüsü hədəf ölçüsünə qədər sıxılır.",
            "Общий размер результатов всех выбранных файлов сжимается до целевого размера.",
            "The combined size of all selected files' results is squeezed to the target."
        )
    }

    pub fn settings_saved_note(self) -> &'static str {
        tr!(
            self,
            "Dəyişiklik dərhal tətbiq olunur və yadda saxlanılır.",
            "Изменения применяются сразу и сохраняются.",
            "Changes are applied immediately and are saved."
        )
    }

    // ---- Update line -----------------------------------------------------------

    pub fn checking_updates_button(self) -> &'static str {
        tr!(self, "Yoxlanılır...", "Проверка...", "Checking...")
    }

    pub fn check_for_updates(self) -> &'static str {
        tr!(
            self,
            "Yeniləməni yoxla",
            "Проверить обновления",
            "Check for updates"
        )
    }

    pub fn checking_updates_line(self) -> &'static str {
        tr!(
            self,
            "Yeniləmələr GitHub-dan yoxlanılır...",
            "Проверка обновлений на GitHub...",
            "Checking GitHub for updates..."
        )
    }

    pub fn new_version(self, latest: &str, current: &str) -> String {
        tr!(
            self,
            "Yeni versiya v{} mövcuddur (hazırkı: v{}).",
            "Доступна новая версия v{} (текущая: v{}).",
            "A new version v{} is available (current: v{})."
        )
        .replace("{}", latest)
        .replacen("{}", current, 1)
    }

    pub fn downloading(self) -> &'static str {
        tr!(self, "Yüklənir...", "Загрузка...", "Downloading...")
    }

    pub fn update_button(self) -> &'static str {
        tr!(self, "Yenilə", "Обновить", "Update")
    }

    pub fn dismiss(self) -> &'static str {
        tr!(self, "Burax", "Скрыть", "Dismiss")
    }

    pub fn release_page(self) -> &'static str {
        tr!(self, "Release səhifəsi", "Страница релиза", "Release page")
    }

    pub fn update_missing_asset(self) -> &'static str {
        tr!(
            self,
            "Release-də FileSqueezer.exe faylı tapılmadı. Release səhifəsindən əl ilə yükləyin.",
            "В релизе не найден файл FileSqueezer.exe. Скачайте его вручную со страницы релизов.",
            "FileSqueezer.exe was not found in the release. Download it manually from the releases page."
        )
    }

    pub fn update_check_failed(self, error: &str) -> String {
        tr!(
            self,
            "Yeniləmə yoxlanıldı, amma GitHub ilə əlaqə alınmadı: {}",
            "Проверка обновлений выполнена, но связаться с GitHub не удалось: {}",
            "The update check completed, but GitHub could not be reached: {}"
        )
        .replace("{}", error)
    }

    pub fn update_apply_failed(self, error: &str) -> String {
        tr!(
            self,
            "Yeniləməni tətbiq etmək alınmadı: {}",
            "Не удалось применить обновление: {}",
            "Could not apply the update: {}"
        )
        .replace("{}", error)
    }

    pub fn update_download_failed(self, error: &str) -> String {
        tr!(
            self,
            "Yeniləmə yüklənmədi: {}",
            "Не удалось скачать обновление: {}",
            "The update could not be downloaded: {}"
        )
        .replace("{}", error)
    }

    pub fn drop_overlay(self) -> &'static str {
        tr!(
            self,
            "Faylları buraxın",
            "Отпустите файлы здесь",
            "Drop files here"
        )
    }

    // ---- Squeeze progress labels -----------------------------------------------

    pub fn progress_reading_pdf(self) -> &'static str {
        tr!(self, "PDF oxunur...", "Чтение PDF...", "Reading PDF...")
    }

    pub fn progress_squeezing_images(self) -> &'static str {
        tr!(
            self,
            "Şəkillər sıxılır...",
            "Сжатие изображений...",
            "Squeezing images..."
        )
    }

    pub fn progress_writing_result(self) -> &'static str {
        tr!(
            self,
            "Nəticə yazılır...",
            "Запись результата...",
            "Writing result..."
        )
    }

    pub fn progress_done(self) -> &'static str {
        tr!(self, "Hazır", "Готово", "Done")
    }

    pub fn progress_reading_image(self) -> &'static str {
        tr!(
            self,
            "Şəkil oxunur...",
            "Чтение изображения...",
            "Reading image..."
        )
    }

    pub fn progress_squeezing_image(self) -> &'static str {
        tr!(
            self,
            "Şəkil sıxılır...",
            "Сжатие изображения...",
            "Squeezing image..."
        )
    }

    pub fn progress_reading_file(self) -> &'static str {
        tr!(self, "Fayl oxunur...", "Чтение файла...", "Reading file...")
    }

    pub fn progress_writing_pdf(self) -> &'static str {
        tr!(self, "PDF yazılır...", "Запись PDF...", "Writing PDF...")
    }

    // ---- Squeeze and folder errors ---------------------------------------------

    pub fn err_no_free_folder_name(self) -> &'static str {
        tr!(
            self,
            "Sərbəst qovluq adı tapılmadı.",
            "Не удалось найти свободное имя папки.",
            "No free folder name was found."
        )
    }

    pub fn err_cannot_create_folder(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} qovluğu yaradıla bilmədi: {}",
            "Не удалось создать папку {}: {}",
            "Could not create folder {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_file_not_found(self, path: &str) -> String {
        tr!(
            self,
            "Fayl tapılmadı: {}",
            "Файл не найден: {}",
            "File not found: {}"
        )
        .replace("{}", path)
    }

    pub fn err_unsupported_type(self, ext: &str, supported: &str) -> String {
        tr!(
            self,
            "Dəstəklənməyən fayl növü .{}. Dəstəklənənlər: {}",
            "Неподдерживаемый тип файла .{}. Поддерживаются: {}",
            "Unsupported file type .{}. Supported: {}"
        )
        .replacen("{}", ext, 1)
        .replacen("{}", supported, 1)
    }

    pub fn err_no_free_output_name(self) -> &'static str {
        tr!(
            self,
            "Sərbəst çıxış fayl adı tapılmadı.",
            "Не удалось найти свободное имя выходного файла.",
            "No free output file name is available."
        )
    }

    pub fn err_cannot_create(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} yaradıla bilmədi: {}",
            "Не удалось создать {}: {}",
            "Cannot create {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_cannot_read(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} oxuna bilmədi: {}",
            "Не удалось прочитать {}: {}",
            "Cannot read {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_no_picture_recompressed(self) -> &'static str {
        tr!(
            self,
            "Heç bir şəkil yenidən sıxıla bilmədi.",
            "Не удалось повторно сжать ни одно изображение.",
            "No picture could be recompressed."
        )
    }

    pub fn err_unsupported_picture(self, ext: &str) -> String {
        tr!(
            self,
            "Dəstəklənməyən şəkil növü .{}.",
            "Неподдерживаемый тип изображения .{}.",
            "Unsupported picture type .{}."
        )
        .replace("{}", ext)
    }

    pub fn err_could_not_open(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} açıla bilmədi: {}",
            "Не удалось открыть {}: {}",
            "Could not open {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_could_not_read_format(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} formatı oxunmadı: {}",
            "Не удалось определить формат {}: {}",
            "Could not read the format of {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_could_not_decode_image(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} şəkli oxunmadı: {}",
            "Не удалось декодировать изображение {}: {}",
            "Could not decode image {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_could_not_open_image(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} şəkli açıla bilmədi: {}",
            "Не удалось открыть изображение {}: {}",
            "Could not open image {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_zero_image_size(self) -> &'static str {
        tr!(
            self,
            "Şəklin ölçüsü sıfırdır.",
            "Размеры изображения равны нулю.",
            "The image dimensions are zero."
        )
    }

    pub fn err_image_too_large(self, width: u32, height: u32) -> String {
        tr!(
            self,
            "Şəkil çox böyükdür ({}×{} px).",
            "Изображение слишком большое ({}×{} px).",
            "The image is too large ({}×{} px)."
        )
        .replacen("{}", &width.to_string(), 1)
        .replacen("{}", &height.to_string(), 1)
    }

    pub fn err_image_not_squeezed(self) -> &'static str {
        tr!(
            self,
            "Şəkil sıxıla bilmədi.",
            "Не удалось сжать изображение.",
            "The image could not be squeezed."
        )
    }

    pub fn err_could_not_write(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} yazıla bilmədi: {}",
            "Не удалось записать {}: {}",
            "Could not write {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_png_encode(self, error: &str) -> String {
        tr!(
            self,
            "PNG kodlanmadı: {}",
            "Ошибка кодирования PNG: {}",
            "PNG encoding failed: {}"
        )
        .replace("{}", error)
    }

    pub fn err_jpeg_encode(self, error: &str) -> String {
        tr!(
            self,
            "JPEG kodlanmadı: {}",
            "Ошибка кодирования JPEG: {}",
            "JPEG encoding failed: {}"
        )
        .replace("{}", error)
    }

    pub fn err_unsupported_image_format(self) -> &'static str {
        tr!(
            self,
            "Dəstəklənməyən şəkil formatı.",
            "Неподдерживаемый формат изображения.",
            "Unsupported image format."
        )
    }

    pub fn err_cannot_replace(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} əvəz edilə bilmədi: {}",
            "Не удалось заменить {}: {}",
            "Cannot replace {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_cannot_move(self, source: &str, target: &str, error: &str) -> String {
        tr!(
            self,
            "{} faylı {} yerinə köçürülə bilmədi: {}",
            "Не удалось переместить {} в {}: {}",
            "Cannot move {} to {}: {}"
        )
        .replacen("{}", source, 1)
        .replacen("{}", target, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_not_valid_office(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} düzgün Office faylı deyil: {}",
            "{} не является корректным файлом Office: {}",
            "{} is not a valid Office file: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_cannot_read_entry(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} faylından qeyd oxuna bilmədi: {}",
            "Не удалось прочитать запись из {}: {}",
            "Cannot read an entry from {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_could_not_read_named(self, name: &str, error: &str) -> String {
        tr!(
            self,
            "{} oxuna bilmədi: {}",
            "Не удалось прочитать {}: {}",
            "Cannot read {}: {}"
        )
        .replacen("{}", name, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_cannot_write_result(self, error: &str) -> String {
        tr!(
            self,
            "Nəticə yazıla bilmədi: {}",
            "Не удалось записать результат: {}",
            "Cannot write the result: {}"
        )
        .replace("{}", error)
    }

    pub fn err_cannot_finish_result(self, error: &str) -> String {
        tr!(
            self,
            "Nəticə tamamlana bilmədi: {}",
            "Не удалось завершить запись результата: {}",
            "Cannot finish the result: {}"
        )
        .replace("{}", error)
    }

    pub fn err_cannot_read_as_pdf(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} PDF kimi oxuna bilmədi: {}",
            "Не удалось прочитать {} как PDF: {}",
            "Cannot read {} as a PDF: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_cannot_write_path(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} yazıla bilmədi: {}",
            "Не удалось записать {}: {}",
            "Cannot write {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    // ---- Update checker errors -------------------------------------------------

    pub fn err_https_only(self) -> &'static str {
        tr!(
            self,
            "Yalnız HTTPS yeniləmə URL-i dəstəklənir.",
            "Поддерживаются только HTTPS-адреса обновлений.",
            "Only HTTPS update URLs are supported."
        )
    }

    pub fn err_update_no_host(self) -> &'static str {
        tr!(
            self,
            "Yeniləmə URL-ində host yoxdur.",
            "В адресе обновления отсутствует хост.",
            "The update URL has no host."
        )
    }

    pub fn update_ctx_session(self) -> &'static str {
        tr!(
            self,
            "WinHTTP sessiyası açıla bilmədi",
            "Не удалось открыть сеанс WinHTTP",
            "Could not open a WinHTTP session"
        )
    }

    pub fn update_ctx_connect(self) -> &'static str {
        tr!(
            self,
            "GitHub ilə əlaqə yaradıla bilmədi",
            "Не удалось подключиться к GitHub",
            "Could not connect to GitHub"
        )
    }

    pub fn update_ctx_create_request(self) -> &'static str {
        tr!(
            self,
            "Yeniləmə sorğusu yaradıla bilmədi",
            "Не удалось создать запрос обновления",
            "Could not create the update request"
        )
    }

    pub fn update_ctx_send_request(self) -> &'static str {
        tr!(
            self,
            "Yeniləmə sorğusu göndərilə bilmədi",
            "Не удалось отправить запрос обновления",
            "Could not send the update request"
        )
    }

    pub fn update_ctx_no_answer(self) -> &'static str {
        tr!(
            self,
            "GitHub yeniləmə sorğusuna cavab vermədi",
            "GitHub не ответил на запрос обновления",
            "GitHub did not answer the update request"
        )
    }

    pub fn update_ctx_read_status(self) -> &'static str {
        tr!(
            self,
            "GitHub cavabının statusu oxuna bilmədi",
            "Не удалось прочитать статус ответа GitHub",
            "Could not read the GitHub response status"
        )
    }

    pub fn update_ctx_read_response(self) -> &'static str {
        tr!(
            self,
            "GitHub cavabı oxuna bilmədi",
            "Не удалось прочитать ответ GitHub",
            "Could not read the GitHub response"
        )
    }

    pub fn err_update_http_status(self, status: u32) -> String {
        tr!(
            self,
            "GitHub HTTP {} qaytardı.",
            "GitHub вернул HTTP {}.",
            "GitHub returned HTTP {}."
        )
        .replace("{}", &status.to_string())
    }

    pub fn err_update_download_create(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} faylı yaradıla bilmədi: {}",
            "Не удалось создать {}: {}",
            "Could not create {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_update_download_write(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} faylına yazıla bilmədi: {}",
            "Не удалось записать в {}: {}",
            "Could not write to {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_update_download_finish(self, path: &str, error: &str) -> String {
        tr!(
            self,
            "{} faylının yazılması tamamlana bilmədi: {}",
            "Не удалось завершить запись {}: {}",
            "Could not finish writing {}: {}"
        )
        .replacen("{}", path, 1)
        .replacen("{}", error, 1)
    }

    pub fn err_update_invalid_release(self, error: &str) -> String {
        tr!(
            self,
            "GitHub etibarsız release qaytardı: {}",
            "GitHub вернул некорректные данные релиза: {}",
            "GitHub returned an invalid release: {}"
        )
        .replace("{}", error)
    }

    pub fn err_update_locate_exe(self, error: &str) -> String {
        tr!(
            self,
            "İşləyən exe faylı tapılmadı: {}",
            "Не удалось найти запущенный исполняемый файл: {}",
            "Could not locate the running executable: {}"
        )
        .replace("{}", error)
    }

    pub fn err_update_write_launcher(self, error: &str) -> String {
        tr!(
            self,
            "Yeniləmə başladıcısı yazıla bilmədi: {}",
            "Не удалось записать средство запуска обновления: {}",
            "Could not write the update launcher: {}"
        )
        .replace("{}", error)
    }

    pub fn err_update_start_launcher(self, error: &str) -> String {
        tr!(
            self,
            "Yeniləmə başladıcısı başladıla bilmədi: {}",
            "Не удалось запустить средство запуска обновления: {}",
            "Could not start the update launcher: {}"
        )
        .replace("{}", error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_native_name_and_its_own_folder() {
        assert_eq!(
            Language::ALL.map(Language::native_name),
            ["Azərbaycanca", "Русский", "English"]
        );
        assert_eq!(
            Language::ALL.map(Language::result_subfolder_name),
            ["Sıxılmış fayllar", "Сжатые файлы", "Squeezed files"]
        );
        assert_eq!(Language::default(), Language::Azerbaijani);
        assert_eq!(
            Language::Azerbaijani.added_to_queue(1),
            "1 fayl növbəyə əlavə edildi. Sıxmaq üçün \"Sıx\" düyməsini basın."
        );
        assert_eq!(
            Language::Russian.added_to_queue(1),
            "Добавлено в очередь: 1 файл. Нажмите «Сжать», чтобы начать."
        );
        assert_eq!(
            Language::Russian.added_to_queue(2),
            "Добавлено в очередь: 2 файла. Нажмите «Сжать», чтобы начать."
        );
        assert_eq!(
            Language::Russian.added_to_queue(5),
            "Добавлено в очередь: 5 файлов. Нажмите «Сжать», чтобы начать."
        );
        assert_eq!(
            Language::English.added_to_queue(1),
            "1 file added to the queue. Press \"Squeeze\" to start."
        );
        assert_eq!(
            Language::English.added_to_queue(3),
            "3 files added to the queue. Press \"Squeeze\" to start."
        );
        assert_eq!(
            Language::Russian.finished_success(21),
            "Сжатие завершено. Целевой размер достигнут для 21 файла."
        );
        assert_eq!(
            Language::Russian.finished_success(2),
            "Сжатие завершено. Целевой размер достигнут для 2 файлов."
        );
        assert_eq!(
            Language::Russian.cancelled_status(0, 1),
            "Сжатие отменено. В очереди остался 1 файл."
        );
        assert_eq!(
            Language::Russian.cancelled_status(2, 3),
            "Сжатие отменено. Завершено: 2 файла, осталось в очереди: 3 файла."
        );
        assert_eq!(
            Language::English.cancelled_status(1, 2),
            "Squeezing was cancelled. 1 file completed, 2 files remaining in the queue."
        );
    }

    #[test]
    fn language_names_roundtrip_through_settings_json() {
        for language in Language::ALL {
            let text = serde_json::to_string(&language).unwrap();
            let parsed: Language = serde_json::from_str(&text).unwrap();
            assert_eq!(parsed, language);
        }
        assert_eq!(
            serde_json::from_str::<Language>("\"ru\"").unwrap(),
            Language::Russian
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"en\"").unwrap(),
            Language::English
        );
        assert!(serde_json::from_str::<Language>("\"xx\"").is_err());
    }
}
