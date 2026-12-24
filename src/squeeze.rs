//! Shrink Office Open XML and PDF files by recompressing the pictures they
//! already contain.
//!
//! Nothing is removed: every sheet, slide, paragraph, formula, page and image
//! stays in the document.  For OOXML packages (`.xlsx`, `.docx`, `.pptx`, ...)
//! the media entries are re-encoded and the package relationship targets plus
//! `[Content_Types].xml` are updated when a PNG becomes a JPEG.  For PDF files
//! the image XObjects are replaced in place, while text and vector content are
//! left untouched.
//!
//! The original file is never modified.  The caller receives the path of a new
//! `<stem>_1.<ext>` file next to the source (or in the selected output folder);

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use image::{DynamicImage, GenericImageView, ImageDecoder, ImageFormat};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::i18n::Language;

pub const DEFAULT_TARGET_MB: f64 = 5.0;

/// JPEG quality ladder, from best to smallest.
const QUALITIES: &[u8] = &[92, 88, 84, 78, 72, 64, 56, 48, 40, 32, 24, 16];

/// Picture dimension ladder. `None` means "keep the original size".
const DIMENSIONS: &[Option<u32>] = &[
    None,
    Some(2400),
    Some(1900),
    Some(1500),
    Some(1150),
    Some(900),
    Some(700),
    Some(540),
    Some(420),
    Some(320),
    Some(240),
    Some(180),
];

/// Error string returned when the caller's cancellation callback asks the
/// squeeze to stop.  Callers can test it with [`is_cancelled_error`].
pub const CANCELLED_ERROR: &str = "Sıxma ləğv edildi.";

pub fn is_cancelled_error(error: &str) -> bool {
    error == CANCELLED_ERROR
}

fn ensure_not_cancelled(cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err(CANCELLED_ERROR.to_string())
    } else {
        Ok(())
    }
}

/// File types whose embedded pictures can be recompressed safely.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm", "potx", "ppsx",
    "pdf", "png", "jpg", "jpeg",
];

#[derive(Clone, Debug)]
pub struct Options {
    /// Target size in MiB. The compressor stops at the first quality that
    /// reaches it; if even the lowest quality cannot reach it, the smallest
    /// result is kept and the report says so.
    pub target_mb: f64,
    /// Language of progress labels and error messages.
    pub language: Language,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            target_mb: DEFAULT_TARGET_MB,
            language: Language::Azerbaijani,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    #[allow(dead_code)]
    pub input: PathBuf,
    pub output: PathBuf,
    pub original_bytes: u64,
    pub output_bytes: u64,
    pub target_bytes: u64,
    pub images_seen: usize,
    pub images_changed: usize,
    pub quality: u8,
    pub max_dimension: Option<u32>,
}

impl Report {
    pub fn under_target(&self) -> bool {
        self.output_bytes <= self.target_bytes
    }

    pub fn saved_bytes(&self) -> u64 {
        self.original_bytes.saturating_sub(self.output_bytes)
    }

    pub fn saved_percent(&self) -> f64 {
        if self.original_bytes == 0 {
            0.0
        } else {
            self.saved_bytes() as f64 * 100.0 / self.original_bytes as f64
        }
    }

    #[allow(dead_code)]
    pub fn summary(&self) -> String {
        let original = format_bytes(self.original_bytes);
        let output = format_bytes(self.output_bytes);
        let saved = self.saved_percent();
        let target = format_bytes(self.target_bytes);
        if self.under_target() {
            format!(
                "{} -> {} ({:.1}% smaller), under the {} target. {} of {} picture(s) recompressed.",
                original, output, saved, target, self.images_changed, self.images_seen
            )
        } else {
            format!(
                "{} -> {} ({:.1}% smaller). The {} target was not reached; the smallest possible result was kept. {} of {} picture(s) recompressed.",
                original, output, saved, target, self.images_changed, self.images_seen
            )
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    if bytes as f64 >= MIB {
        format!("{:.2} MB", bytes as f64 / MIB)
    } else if bytes as f64 >= KIB {
        format!("{:.0} KB", bytes as f64 / KIB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn is_supported(path: &Path) -> bool {
    SUPPORTED_EXTENSIONS.contains(&extension(path).as_str())
}

/// Standalone picture files (`.png`, `.jpg`, `.jpeg`) are re-encoded directly
/// instead of being unpacked from a document.
pub fn is_image(path: &Path) -> bool {
    matches!(extension(path).as_str(), "png" | "jpg" | "jpeg")
}

/// Suggested output path. The result is written next to the source (or into
/// `output_dir`) and named `<stem>_1.<extension>`, `<stem>_2.<extension>`, ...
/// picking the first suffix that does not exist yet. Existing files are never
/// overwritten.
#[allow(dead_code)]
pub fn suggested_output(input: &Path, output_dir: Option<&Path>) -> PathBuf {
    let parent = output_dir
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| input.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let ext = input
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let mut counter = 1u32;
    loop {
        let name = if ext.is_empty() {
            format!("{stem}_{counter}")
        } else {
            format!("{stem}_{counter}.{ext}")
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

/// Reserves the next free `<stem>_N.<ext>` output path with an exclusive
/// create so two concurrently running instances never pick the same name.
/// The returned guard removes the placeholder again unless it is kept.
struct OutputReservation {
    path: PathBuf,
    keep: bool,
}

impl OutputReservation {
    fn new(input: &Path, output_dir: Option<&Path>, language: Language) -> Result<Self, String> {
        let parent = output_dir
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .or_else(|| input.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let stem = input
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("file");
        let ext = input
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        let mut counter = 1u32;
        loop {
            let name = if ext.is_empty() {
                format!("{stem}_{counter}")
            } else {
                format!("{stem}_{counter}.{ext}")
            };
            let candidate = parent.join(name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(_) => {
                    return Ok(Self {
                        path: candidate,
                        keep: false,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    counter = counter.saturating_add(1);
                    if counter == u32::MAX {
                        return Err(language.err_no_free_output_name().to_string());
                    }
                }
                Err(error) => {
                    return Err(language
                        .err_cannot_create(&candidate.display().to_string(), &error.to_string()));
                }
            }
        }
    }
}

impl Drop for OutputReservation {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[allow(dead_code)]
pub fn squeeze_file(
    input: &Path,
    output_dir: Option<&Path>,
    options: &Options,
) -> Result<Report, String> {
    squeeze_file_with_progress(input, output_dir, options, &|_, _| {}, &|| false)
}

/// Squeezes `input` like [`squeeze_file`], reporting overall progress
/// (`0.0..=1.0` plus a human readable stage label) through `progress` and
/// polling `cancelled` so the work can be stopped promptly.  When cancelled,
/// no output file is left behind and `Err(CANCELLED_ERROR)` is returned.
pub fn squeeze_file_with_progress(
    input: &Path,
    output_dir: Option<&Path>,
    options: &Options,
    progress: &dyn Fn(f32, &str),
    cancelled: &dyn Fn() -> bool,
) -> Result<Report, String> {
    let language = options.language;
    if !input.is_file() {
        return Err(language.err_file_not_found(&input.display().to_string()));
    }
    let ext = extension(input);
    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(language.err_unsupported_type(&ext, &SUPPORTED_EXTENSIONS.join(", ")));
    }

    let original_bytes = fs::metadata(input)
        .map_err(|e| language.err_cannot_read(&input.display().to_string(), &e.to_string()))?
        .len();
    let target_mb = options.target_mb.max(0.1);
    let target_bytes = (target_mb * 1024.0 * 1024.0).round() as u64;
    let mut reservation = OutputReservation::new(input, output_dir, language)?;
    let output = reservation.path.clone();
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                language.err_cannot_create(&parent.display().to_string(), &e.to_string())
            })?;
        }
    }

    // Try the highest quality at full resolution first. When the target is
    // not reached, lower the JPEG quality further and then reduce the picture
    // pixel dimensions, without any lower bound other than readability, so
    // the program always produces the smallest result it can. For every
    // resolution the highest quality that still meets the target is chosen.
    let qualities = QUALITIES;
    let dimensions = DIMENSIONS;

    let temp = temporary_path(&output);
    let best_temp = output.with_file_name(format!(
        ".{}.{}.best.tmp",
        output
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("result"),
        std::process::id()
    ));

    let inner = || -> Result<Report, String> {
        if is_image(input) {
            return squeeze_image(
                input,
                &output,
                original_bytes,
                target_bytes,
                progress,
                cancelled,
                language,
            );
        }
        progress(0.0, language.preparing());
        ensure_not_cancelled(cancelled)?;
        let mut pdf_job = if ext == "pdf" {
            progress(0.01, language.progress_reading_pdf());
            Some(PdfJob::load(
                input,
                &|sub: f32, label: &str| {
                    progress(0.01 + 0.11 * sub.clamp(0.0, 1.0), label);
                },
                cancelled,
                language,
            )?)
        } else {
            None
        };
        ensure_not_cancelled(cancelled)?;
        let pdf_full_dimension = pdf_job.as_ref().and_then(PdfJob::max_dimension);
        progress(0.12, language.progress_squeezing_images());

        // Each `evaluate` call tries one (dimension, quality) pair.  Spread
        // the progress over a generous attempt budget so the bar advances on
        // every pass, including the dimension ladder for oversized files.
        const ATTEMPT_BUDGET: f32 = 16.0;
        let mut attempts = 0usize;
        let mut evaluate = |quality: u8, max_dim: Option<u32>| -> Result<Report, String> {
            ensure_not_cancelled(cancelled)?;
            let attempt_index = attempts;
            attempts = attempts.saturating_add(1);
            let base = 0.12 + 0.73 * (attempt_index as f32 / ATTEMPT_BUDGET).min(1.0);
            let span = 0.73 / ATTEMPT_BUDGET;
            let sub_progress = |sub: f32, label: &str| {
                let fraction = base + span * sub.clamp(0.0, 1.0);
                progress(fraction.min(0.85), label);
            };
            let _ = fs::remove_file(&temp);
            let result = match &mut pdf_job {
                Some(job) => {
                    job.render(&temp, quality, max_dim, &sub_progress, cancelled, language)
                }
                None => squeeze_zip(
                    input,
                    &temp,
                    quality,
                    max_dim,
                    &sub_progress,
                    cancelled,
                    language,
                ),
            };
            let (images_seen, images_changed) = match result {
                Ok(value) => value,
                Err(error) => {
                    let _ = fs::remove_file(&temp);
                    return Err(error);
                }
            };
            if let Err(error) = ensure_not_cancelled(cancelled) {
                let _ = fs::remove_file(&temp);
                return Err(error);
            }
            let output_bytes = fs::metadata(&temp)
                .map_err(|e| language.err_cannot_read(&temp.display().to_string(), &e.to_string()))?
                .len();
            Ok(Report {
                input: input.to_path_buf(),
                output: output.clone(),
                original_bytes,
                output_bytes,
                target_bytes,
                images_seen,
                images_changed,
                quality,
                max_dimension: max_dim,
            })
        };

        let mut smallest: Option<Report> = None;
        let mut reachable: Option<Report> = None;
        let mut full_tried = false;

        'dimensions: for &dim in dimensions {
            ensure_not_cancelled(cancelled)?;
            if let Some(full) = pdf_full_dimension {
                // A dimension at or above the largest original picture is the
                // same as "no resizing"; do not evaluate it twice.
                if dim.map_or(false, |limit| limit >= full) {
                    if full_tried {
                        continue;
                    }
                }
                if dim.is_none() {
                    full_tried = true;
                }
            }

            let low_quality = *qualities.last().unwrap();
            let low = evaluate(low_quality, dim)?;
            if low.output_bytes > target_bytes {
                // Even the lowest quality at this resolution is above target.
                // Keep it only if it is the smallest result so far, then try
                // smaller picture dimensions.
                let smaller = smallest
                    .as_ref()
                    .map(|current| low.output_bytes < current.output_bytes)
                    .unwrap_or(true);
                if smaller {
                    replace_file(&temp, &best_temp, language)?;
                    smallest = Some(low);
                } else {
                    let _ = fs::remove_file(&temp);
                }
                continue;
            }

            // The target is reachable at this resolution: find the highest
            // quality that still meets it with a binary search over the ladder.
            replace_file(&temp, &best_temp, language)?;
            let mut chosen = low;
            let mut left = 0usize;
            let mut right = qualities.len() - 1;
            while left < right {
                ensure_not_cancelled(cancelled)?;
                let mid = (left + right) / 2;
                let candidate = evaluate(qualities[mid], dim)?;
                if candidate.output_bytes <= target_bytes {
                    replace_file(&temp, &best_temp, language)?;
                    chosen = candidate;
                    right = mid;
                } else {
                    let _ = fs::remove_file(&temp);
                    left = mid + 1;
                }
            }
            reachable = Some(chosen);
            break 'dimensions;
        }

        ensure_not_cancelled(cancelled)?;
        let report = match reachable.or(smallest) {
            Some(report) => report,
            None => return Err(language.err_no_picture_recompressed().to_string()),
        };
        progress(0.92, language.progress_writing_result());
        replace_file(&best_temp, &output, language)?;
        progress(1.0, language.progress_done());
        Ok(report)
    };

    let result = inner();
    let _ = fs::remove_file(&temp);
    match result {
        Ok(report) => {
            reservation.keep = true;
            Ok(report)
        }
        Err(error) => {
            let _ = fs::remove_file(&best_temp);
            Err(error)
        }
    }
}

/// Squeezes a standalone `.png`, `.jpg` or `.jpeg` picture. The picture is
/// decoded once, then re-encoded with the same file format while the quality
/// and the pixel dimensions are lowered until the target size is reached.
/// Transparency and the original orientation are preserved.
fn squeeze_image(
    input: &Path,
    output: &Path,
    original_bytes: u64,
    target_bytes: u64,
    progress: &dyn Fn(f32, &str),
    cancelled: &dyn Fn() -> bool,
    language: Language,
) -> Result<Report, String> {
    let ext = extension(input);
    let format = match ext.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        _ => return Err(language.err_unsupported_picture(&ext)),
    };

    progress(0.02, language.progress_reading_image());
    ensure_not_cancelled(cancelled)?;
    let reader = image::ImageReader::open(input)
        .map_err(|e| language.err_could_not_open(&input.display().to_string(), &e.to_string()))?
        .with_guessed_format()
        .map_err(|e| {
            language.err_could_not_read_format(&input.display().to_string(), &e.to_string())
        })?;
    let mut decoder = reader.into_decoder().map_err(|e| {
        language.err_could_not_decode_image(&input.display().to_string(), &e.to_string())
    })?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut source = DynamicImage::from_decoder(decoder).map_err(|e| {
        language.err_could_not_open_image(&input.display().to_string(), &e.to_string())
    })?;
    source.apply_orientation(orientation);
    let (width, height) = source.dimensions();
    if width == 0 || height == 0 {
        return Err(language.err_zero_image_size().to_string());
    }
    if u64::from(width) * u64::from(height) > 120_000_000 {
        return Err(language.err_image_too_large(width, height));
    }
    ensure_not_cancelled(cancelled)?;

    // `best` keeps the smallest result seen so far, `reachable` the largest
    // picture that still fits under the target.
    let mut best: Option<(Vec<u8>, u8, Option<u32>)> = None;
    let mut reachable: Option<(Vec<u8>, u8, Option<u32>)> = None;
    let total_steps = DIMENSIONS.len().max(1) as f32;

    'dimensions: for (step, &dim) in DIMENSIONS.iter().enumerate() {
        ensure_not_cancelled(cancelled)?;
        let effective = dim.filter(|limit| width.max(height) > *limit);
        let resized = effective
            .map(|limit| source.resize(limit, limit, image::imageops::FilterType::Lanczos3));
        let picture = resized.as_ref().unwrap_or(&source);
        let base = 0.05 + 0.85 * (step as f32 / total_steps);

        if format == ImageFormat::Png {
            // PNG is lossless, so only the pixel dimensions can make it
            // smaller. The encoder itself always uses the best compression.
            progress(base, language.progress_squeezing_image());
            let encoded = encode_image(picture, format, 100, language)?;
            if encoded.len() as u64 <= target_bytes {
                reachable = Some((encoded, 100, effective));
                break 'dimensions;
            }
            if best
                .as_ref()
                .map(|current| encoded.len() < current.0.len())
                .unwrap_or(true)
            {
                best = Some((encoded, 100, effective));
            }
            continue;
        }

        let lowest_quality = *QUALITIES.last().unwrap_or(&16);
        progress(base, language.progress_squeezing_image());
        let low = encode_image(picture, format, lowest_quality, language)?;
        if low.len() as u64 > target_bytes {
            if best
                .as_ref()
                .map(|current| low.len() < current.0.len())
                .unwrap_or(true)
            {
                best = Some((low, lowest_quality, effective));
            }
            continue;
        }

        // The target is reachable at this resolution: binary search for the
        // highest quality that still meets it.
        let mut chosen = (low, lowest_quality);
        let mut left = 0usize;
        let mut right = QUALITIES.len().saturating_sub(1);
        while left < right {
            ensure_not_cancelled(cancelled)?;
            let mid = (left + right) / 2;
            let candidate = encode_image(picture, format, QUALITIES[mid], language)?;
            if candidate.len() as u64 <= target_bytes {
                chosen = (candidate, QUALITIES[mid]);
                right = mid;
            } else {
                left = mid + 1;
            }
        }
        reachable = Some((chosen.0, chosen.1, effective));
        break 'dimensions;
    }

    ensure_not_cancelled(cancelled)?;
    let (mut bytes, mut quality, mut max_dimension) = reachable
        .or(best)
        .ok_or_else(|| language.err_image_not_squeezed().to_string())?;
    let mut changed = true;
    if bytes.len() as u64 >= original_bytes {
        // Never inflate a picture that is already as small as it can be.
        bytes = fs::read(input)
            .map_err(|e| language.err_cannot_read(&input.display().to_string(), &e.to_string()))?;
        quality = 100;
        max_dimension = None;
        changed = false;
    }

    progress(0.95, language.progress_writing_result());
    ensure_not_cancelled(cancelled)?;
    fs::write(output, &bytes)
        .map_err(|e| language.err_could_not_write(&output.display().to_string(), &e.to_string()))?;
    progress(1.0, language.progress_done());

    Ok(Report {
        input: input.to_path_buf(),
        output: output.to_path_buf(),
        original_bytes,
        output_bytes: bytes.len() as u64,
        target_bytes,
        images_seen: 1,
        images_changed: usize::from(changed),
        quality,
        max_dimension,
    })
}

fn encode_image(
    image: &DynamicImage,
    format: ImageFormat,
    quality: u8,
    language: Language,
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    match format {
        ImageFormat::Png => {
            let encoder = image::codecs::png::PngEncoder::new_with_quality(
                &mut bytes,
                image::codecs::png::CompressionType::Best,
                image::codecs::png::FilterType::Adaptive,
            );
            image
                .write_with_encoder(encoder)
                .map_err(|e| language.err_png_encode(&e.to_string()))?;
        }
        ImageFormat::Jpeg => {
            let rgb = image.to_rgb8();
            let mut encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
            encoder
                .encode_image(&DynamicImage::ImageRgb8(rgb))
                .map_err(|e| language.err_jpeg_encode(&e.to_string()))?;
        }
        _ => return Err(language.err_unsupported_image_format().to_string()),
    }
    Ok(bytes)
}

fn replace_file(source: &Path, target: &Path, language: Language) -> Result<(), String> {
    if target.exists() {
        fs::remove_file(target).map_err(|e| {
            language.err_cannot_replace(&target.display().to_string(), &e.to_string())
        })?;
    }
    fs::rename(source, target).map_err(|e| {
        language.err_cannot_move(
            &source.display().to_string(),
            &target.display().to_string(),
            &e.to_string(),
        )
    })
}

fn temporary_path(output: &Path) -> PathBuf {
    let name = output
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("result");
    output.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

fn squeeze_zip(
    input: &Path,
    output: &Path,
    quality: u8,
    max_dimension: Option<u32>,
    progress: &dyn Fn(f32, &str),
    cancelled: &dyn Fn() -> bool,
    language: Language,
) -> Result<(usize, usize), String> {
    ensure_not_cancelled(cancelled)?;
    progress(0.0, language.progress_reading_file());
    let file = File::open(input)
        .map_err(|e| language.err_could_not_open(&input.display().to_string(), &e.to_string()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| language.err_not_valid_office(&input.display().to_string(), &e.to_string()))?;

    let archive_len = archive.len().max(1);
    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        ensure_not_cancelled(cancelled)?;
        progress(
            0.20 * index as f32 / archive_len as f32,
            language.progress_reading_file(),
        );
        let mut entry = archive.by_index(index).map_err(|e| {
            language.err_cannot_read_entry(&input.display().to_string(), &e.to_string())
        })?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut data)
            .map_err(|e| language.err_could_not_read_named(&name, &e.to_string()))?;
        entries.push((name, data));
    }

    let mut replacements: HashMap<String, String> = HashMap::new();
    let mut media: HashMap<String, Vec<u8>> = HashMap::new();
    let mut images_seen = 0usize;
    let mut images_changed = 0usize;
    let media_total = entries
        .iter()
        .filter(|(name, _)| is_media_image(name))
        .count()
        .max(1);
    let mut media_done = 0usize;

    for (name, data) in &entries {
        if !is_media_image(name) {
            continue;
        }
        ensure_not_cancelled(cancelled)?;
        media_done += 1;
        progress(
            0.20 + 0.50 * (media_done as f32 / media_total as f32),
            language.progress_squeezing_images(),
        );
        images_seen += 1;
        let Some((encoded, _)) = optimize_image(data, quality, max_dimension) else {
            continue;
        };
        if encoded.len() + 64 >= data.len() {
            continue;
        }
        // Keep .jpg as .jpg; PNG and BMP photos become .jpeg.
        let new_extension = if extension(Path::new(name)) == "jpg" {
            "jpg"
        } else {
            "jpeg"
        };
        let new_name = replace_extension(name, new_extension);
        if new_name == *name {
            continue;
        }
        replacements.insert(name.clone(), new_name.clone());
        media.insert(new_name, encoded);
        images_changed += 1;
    }

    if replacements
        .values()
        .any(|name| name.to_ascii_lowercase().ends_with(".jpeg"))
    {
        for (name, data) in &mut entries {
            if name.eq_ignore_ascii_case("[Content_Types].xml") {
                if let Ok(text) = std::str::from_utf8(data) {
                    if !text.contains("Extension=\"jpeg\"") {
                        let added = text.replace(
                            "</Types>",
                            "<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/></Types>",
                        );
                        if added != text {
                            *data = added.into_bytes();
                        }
                    }
                }
            }
        }
    }

    let mut writer = ZipWriter::new(BufWriter::new(File::create(output).map_err(|e| {
        language.err_cannot_create(&output.display().to_string(), &e.to_string())
    })?));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let entries_total = entries.len().max(1);
    for (index, (name, data)) in entries.into_iter().enumerate() {
        ensure_not_cancelled(cancelled)?;
        progress(
            0.72 + 0.26 * (index as f32 / entries_total as f32),
            language.progress_writing_result(),
        );
        let mut name = name;
        let mut data = data;
        if let Some(new_name) = replacements.get(&name) {
            name = new_name.clone();
            data = media.remove(new_name).unwrap_or_default();
        } else if is_text_reference(&name) && !replacements.is_empty() {
            if let Ok(text) = std::str::from_utf8(&data) {
                let updated = replace_references(text, &replacements);
                if updated != text {
                    data = updated.into_bytes();
                }
            }
        }
        let options = if is_media_image(&name) {
            stored
        } else {
            deflated
        };
        writer
            .start_file(name, options)
            .map_err(|e| language.err_cannot_write_result(&e.to_string()))?;
        writer
            .write_all(&data)
            .map_err(|e| language.err_cannot_write_result(&e.to_string()))?;
    }
    writer
        .finish()
        .map_err(|e| language.err_cannot_finish_result(&e.to_string()))?;

    Ok((images_seen, images_changed))
}

fn is_media_image(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let image = matches!(
        extension(Path::new(&lower)).as_str(),
        "png" | "jpg" | "jpeg" | "bmp"
    );
    image
        && (lower.starts_with("word/media/")
            || lower.starts_with("xl/media/")
            || lower.starts_with("ppt/media/")
            || lower.starts_with("pictures/")
            || lower.starts_with("images/")
            || lower.contains("/images/"))
}

fn is_text_reference(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".rels")
        || lower.ends_with(".xml")
        || lower.ends_with(".vml")
        || lower.ends_with(".opf")
        || lower.ends_with(".manifest")
        || lower.ends_with(".html")
        || lower.ends_with(".xhtml")
}

fn replace_references(text: &str, replacements: &HashMap<String, String>) -> String {
    let mut pairs: Vec<(&String, &String)> = replacements.iter().collect();
    pairs.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
    let mut result = text.to_string();
    for (old, new) in pairs {
        let rel = old.split_once('/').map(|(_, rest)| rest).unwrap_or(old);
        let new_rel = new.split_once('/').map(|(_, rest)| rest).unwrap_or(new);
        let mut candidates = vec![
            (old.clone(), new.clone()),
            (format!("../{rel}"), format!("../{new_rel}")),
            (rel.to_string(), new_rel.to_string()),
        ];
        candidates.sort_by_key(|(candidate, _)| std::cmp::Reverse(candidate.len()));
        candidates.dedup_by(|a, b| a.0 == b.0);
        for (candidate, replacement) in candidates {
            result = result.replace(&candidate, &replacement);
        }
    }
    result
}

fn replace_extension(name: &str, new_extension: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, _)) => format!("{stem}.{new_extension}"),
        None => format!("{name}.{new_extension}"),
    }
}

fn optimize_image(
    data: &[u8],
    quality: u8,
    max_dimension: Option<u32>,
) -> Option<(Vec<u8>, String)> {
    if data.len() > 128 * 1024 * 1024 {
        return None;
    }
    let format = image::guess_format(data).ok()?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Bmp
    ) {
        return None;
    }
    let image = image::load_from_memory(data).ok()?;
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 80_000_000 {
        return None;
    }

    let has_alpha = image.color().has_alpha() && !alpha_is_opaque(&image);
    if has_alpha {
        // Keeping transparency is more important than a few kilobytes.
        return None;
    }

    let (image, resized) = match max_dimension {
        Some(limit) if width.max(height) > limit => {
            let resized = image.resize(limit, limit, image::imageops::FilterType::Lanczos3);
            (resized, true)
        }
        _ => (image, false),
    };

    let rgb = image.to_rgb8();
    let mut encoded = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, quality);
    encoder.encode_image(&DynamicImage::ImageRgb8(rgb)).ok()?;

    if !resized && encoded.len() + 64 >= data.len() {
        return None;
    }
    Some((encoded, "jpeg".to_string()))
}

fn alpha_is_opaque(image: &DynamicImage) -> bool {
    image.to_rgba8().pixels().all(|pixel| pixel[3] == 255)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PdfColor {
    Rgb,
    Gray,
}

/// Resolve the colour space of an image XObject. Both direct device spaces
/// and `ICCBased` arrays (whose profile advertises the component count in
/// `/N`) are recognised, including indirect colour space references.
fn pdf_colorspace(document: &lopdf::Document, object: &Object, depth: u8) -> Option<PdfColor> {
    if depth > 8 {
        return None;
    }
    match object {
        Object::Name(name) => match name.as_slice() {
            b"DeviceRGB" | b"RGB" | b"CalRGB" => Some(PdfColor::Rgb),
            b"DeviceGray" | b"G" | b"CalGray" => Some(PdfColor::Gray),
            _ => None,
        },
        Object::Reference(id) => match document.get_object(*id).ok()? {
            Object::Stream(stream) => pdf_colorspace(
                document,
                &Object::Dictionary(stream.dict.clone()),
                depth + 1,
            ),
            other => pdf_colorspace(document, other, depth + 1),
        },
        Object::Dictionary(dict) => {
            // An ICC profile dictionary is normally wrapped in a stream; this
            // handles a bare dictionary with /N.
            match dict.get(b"N").and_then(Object::as_i64).ok()? {
                1 => Some(PdfColor::Gray),
                3 => Some(PdfColor::Rgb),
                _ => None,
            }
        }
        Object::Array(items) => {
            let first = items.first().and_then(|item| item.as_name().ok())?;
            if first != b"ICCBased" {
                return None;
            }
            let profile = items.get(1)?;
            let dict = match profile {
                Object::Stream(stream) => &stream.dict,
                Object::Reference(id) => match document.get_object(*id).ok()? {
                    Object::Stream(stream) => &stream.dict,
                    Object::Dictionary(dict) => dict,
                    _ => return None,
                },
                Object::Dictionary(dict) => dict,
                _ => return None,
            };
            match dict.get(b"N").and_then(Object::as_i64).ok()? {
                1 => Some(PdfColor::Gray),
                3 => Some(PdfColor::Rgb),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A PDF loaded once. The embedded pictures are decoded once and cached so
/// repeated quality/size attempts do not parse and decode the whole file again.
struct PdfJob {
    document: lopdf::Document,
    images: Vec<PdfImageJob>,
    images_seen: usize,
}

struct PdfImageJob {
    id: ObjectId,
    color: PdfColor,
    source_len: usize,
    original: DynamicImage,
    original_dimensions: (u32, u32),
    cached_dimension: Option<u32>,
    cached: DynamicImage,
}

impl PdfJob {
    fn load(
        input: &Path,
        progress: &dyn Fn(f32, &str),
        cancelled: &dyn Fn() -> bool,
        language: Language,
    ) -> Result<Self, String> {
        ensure_not_cancelled(cancelled)?;
        let document = lopdf::Document::load(input).map_err(|e| {
            language.err_cannot_read_as_pdf(&input.display().to_string(), &e.to_string())
        })?;

        // Masks and soft masks carry transparency; leave them untouched so the
        // main image and its mask always stay dimensionally compatible.
        let mut mask_ids: HashSet<ObjectId> = HashSet::new();
        for object in document.objects.values() {
            if let Object::Stream(stream) = object {
                for key in [b"SMask".as_slice(), b"Mask".as_slice()] {
                    if let Ok(Object::Reference(id)) = stream.dict.get(key) {
                        mask_ids.insert(*id);
                    }
                }
            }
        }

        let mut images_seen = 0usize;
        let mut images = Vec::new();
        let mut decoded_pixels = 0u64;
        const MAX_DECODED_PIXELS: u64 = 220_000_000;
        let object_count = document.objects.len().max(1);

        for (index, (&id, object)) in document.objects.iter().enumerate() {
            ensure_not_cancelled(cancelled)?;
            progress(
                index as f32 / object_count as f32,
                language.progress_reading_pdf(),
            );
            let Object::Stream(stream) = object else {
                continue;
            };
            if !is_pdf_image(stream) {
                continue;
            }
            images_seen += 1;
            if mask_ids.contains(&id) {
                continue;
            }
            let color = match stream.dict.get(b"ColorSpace") {
                Ok(object) => pdf_colorspace(&document, object, 0),
                Err(_) => None,
            };
            let Some(color) = color else {
                continue;
            };
            let width = stream
                .dict
                .get(b"Width")
                .and_then(Object::as_i64)
                .unwrap_or(0);
            let height = stream
                .dict
                .get(b"Height")
                .and_then(Object::as_i64)
                .unwrap_or(0);
            if width <= 0
                || height <= 0
                || width as u64 * height as u64 > 80_000_000
                || decoded_pixels + (width as u64 * height as u64) > MAX_DECODED_PIXELS
            {
                continue;
            }
            let Some(decoded) = decode_pdf_image(stream, color) else {
                continue;
            };
            let dimensions = decoded.dimensions();
            decoded_pixels += u64::from(dimensions.0) * u64::from(dimensions.1);
            images.push(PdfImageJob {
                id,
                color,
                source_len: stream.content.len(),
                cached: decoded.clone(),
                original: decoded,
                original_dimensions: dimensions,
                cached_dimension: None,
            });
        }

        progress(1.0, language.progress_reading_pdf());
        Ok(Self {
            document,
            images,
            images_seen,
        })
    }

    fn max_dimension(&self) -> Option<u32> {
        self.images
            .iter()
            .map(|image| image.original_dimensions.0.max(image.original_dimensions.1))
            .max()
    }

    fn render(
        &mut self,
        output: &Path,
        quality: u8,
        max_dimension: Option<u32>,
        progress: &dyn Fn(f32, &str),
        cancelled: &dyn Fn() -> bool,
        language: Language,
    ) -> Result<(usize, usize), String> {
        let mut document = self.document.clone();
        let mut images_changed = 0usize;
        let image_total = self.images.len().max(1);

        for (index, job) in self.images.iter_mut().enumerate() {
            ensure_not_cancelled(cancelled)?;
            progress(
                0.05 + 0.70 * (index as f32 / image_total as f32),
                language.progress_squeezing_images(),
            );
            let Some(encoded) = job.encode(quality, max_dimension) else {
                continue;
            };
            let Ok(Object::Stream(stream)) = document.get_object_mut(job.id) else {
                continue;
            };
            stream.dict.set("Filter", "DCTDecode");
            stream.dict.remove(b"DecodeParms");
            stream.dict.remove(b"ColorTransform");
            if job.color != PdfColor::Gray {
                // The encoder writes a standard YCbCr JPEG for RGB input.
                stream.dict.set("ColorTransform", 1i64);
            }
            stream.dict.set("BitsPerComponent", 8i64);
            if job.resized(max_dimension) {
                stream.dict.set("Width", i64::from(encoded.width));
                stream.dict.set("Height", i64::from(encoded.height));
            }
            stream.set_content(encoded.bytes);
            images_changed += 1;
        }

        ensure_not_cancelled(cancelled)?;
        progress(0.80, language.progress_writing_pdf());
        let mut file = File::create(output).map_err(|e| {
            language.err_cannot_create(&output.display().to_string(), &e.to_string())
        })?;
        document.save_to(&mut file).map_err(|e| {
            language.err_cannot_write_path(&output.display().to_string(), &e.to_string())
        })?;
        progress(0.98, language.progress_writing_pdf());
        Ok((self.images_seen, images_changed))
    }
}

impl PdfImageJob {
    fn resized(&self, max_dimension: Option<u32>) -> bool {
        match max_dimension {
            Some(limit) => self.original_dimensions.0.max(self.original_dimensions.1) > limit,
            None => false,
        }
    }

    fn image_for_dimension(&mut self, max_dimension: Option<u32>) -> &DynamicImage {
        let limit = match max_dimension {
            Some(limit) if self.resized(Some(limit)) => limit,
            _ => {
                self.cached_dimension = None;
                self.cached = self.original.clone();
                return &self.cached;
            }
        };
        if self.cached_dimension == Some(limit) {
            return &self.cached;
        }
        // Resize down from the previous (larger) cached copy when moving
        // through the descending dimension ladder to save work.
        let source = if self
            .cached_dimension
            .map_or(true, |current| current > limit)
        {
            &self.cached
        } else {
            &self.original
        };
        self.cached = source.resize(limit, limit, image::imageops::FilterType::Lanczos3);
        self.cached_dimension = Some(limit);
        &self.cached
    }

    fn encode(&mut self, quality: u8, max_dimension: Option<u32>) -> Option<PdfEncoded> {
        let resized = self.resized(max_dimension);
        let source_len = self.source_len;
        let color = self.color;
        let image = self.image_for_dimension(max_dimension);
        let (new_width, new_height) = image.dimensions();
        let mut encoded = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, quality);
        let encoded_ok = if color == PdfColor::Gray {
            encoder.encode_image(&image.to_luma8()).is_ok()
        } else {
            encoder.encode_image(&image.to_rgb8()).is_ok()
        };
        if !encoded_ok {
            return None;
        }
        if !resized && encoded.len() + 64 >= source_len {
            return None;
        }
        Some(PdfEncoded {
            bytes: encoded,
            width: new_width,
            height: new_height,
        })
    }
}

struct PdfEncoded {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
}

fn decode_pdf_image(stream: &Stream, color: PdfColor) -> Option<DynamicImage> {
    let width = stream.dict.get(b"Width").and_then(Object::as_i64).ok()?;
    let height = stream.dict.get(b"Height").and_then(Object::as_i64).ok()?;
    if width <= 0 || height <= 0 || width as u64 * height as u64 > 80_000_000 {
        return None;
    }
    if stream
        .dict
        .get(b"ImageMask")
        .and_then(Object::as_bool)
        .unwrap_or(false)
        || stream.dict.get(b"Decode").is_ok()
    {
        return None;
    }
    let filters = stream.filters().unwrap_or_default();
    let has_dct = filters.last().copied() == Some(b"DCTDecode");
    let only_flate = filters.len() <= 1
        && (filters.is_empty() || filters.first().copied() == Some(b"FlateDecode"));

    if has_dct {
        // Plain RGB or grayscale JPEGs (including ICCBased profiles with 3 or
        // 1 components) are re-encoded. CMYK, indexed and other exotic colour
        // spaces are left exactly as they are.
        let jpeg = if filters.len() == 1 {
            stream.content.clone()
        } else {
            stream
                .decompressed_content_with_limit(128 * 1024 * 1024)
                .ok()?
        };
        let decoded = image::load_from_memory(&jpeg).ok()?;
        Some(match color {
            PdfColor::Rgb => DynamicImage::ImageRgb8(decoded.to_rgb8()),
            PdfColor::Gray => DynamicImage::ImageLuma8(decoded.to_luma8()),
        })
    } else if only_flate {
        if stream
            .dict
            .get(b"BitsPerComponent")
            .and_then(Object::as_i64)
            .unwrap_or(8)
            != 8
        {
            return None;
        }
        if !predictor_is_none(stream.dict.get(b"DecodeParms")) {
            return None;
        }
        let mut pixels = stream
            .decompressed_content_with_limit(128 * 1024 * 1024)
            .ok()?;
        match color {
            PdfColor::Rgb => {
                let needed = (width as usize)
                    .saturating_mul(height as usize)
                    .saturating_mul(3);
                if pixels.len() < needed {
                    return None;
                }
                pixels.truncate(needed);
                image::RgbImage::from_raw(width as u32, height as u32, pixels)
                    .map(DynamicImage::ImageRgb8)
            }
            PdfColor::Gray => {
                let needed = (width as usize).saturating_mul(height as usize);
                if pixels.len() < needed {
                    return None;
                }
                pixels.truncate(needed);
                image::GrayImage::from_raw(width as u32, height as u32, pixels)
                    .map(DynamicImage::ImageLuma8)
            }
        }
    } else {
        None
    }
}

fn is_pdf_image(stream: &Stream) -> bool {
    stream
        .dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .map(|name| name == b"Image")
        .unwrap_or(false)
}

fn predictor_is_none(value: Result<&Object, lopdf::Error>) -> bool {
    let Ok(value) = value else {
        return true;
    };
    match value {
        Object::Dictionary(dict) => predictor_ok(dict),
        Object::Array(values) => values.iter().all(|value| match value {
            Object::Dictionary(dict) => predictor_ok(dict),
            _ => false,
        }),
        _ => false,
    }
}

fn predictor_ok(dict: &Dictionary) -> bool {
    match dict.get(b"Predictor").and_then(Object::as_i64) {
        Ok(value) => value == 1,
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pusa-squeeze-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn noisy_png(width: u32, height: u32) -> Vec<u8> {
        let mut image = image::RgbImage::new(width, height);
        let mut state = 0x1234_5678u32;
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
            .write_image(
                image.as_raw(),
                width,
                height,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        bytes
    }

    fn write_docx(path: &Path, png: &[u8]) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("[Content_Types].xml", options).unwrap();
        zip.write_all(br#"<?xml version="1.0"?><Types><Default Extension="png" ContentType="image/png"/><Default Extension="xml" ContentType="application/xml"/></Types>"#)
            .unwrap();
        zip.start_file("word/document.xml", options).unwrap();
        zip.write_all(b"<w:document>hello</w:document>").unwrap();
        zip.start_file("word/_rels/document.xml.rels", options)
            .unwrap();
        zip.write_all(br#"<Relationships><Relationship Id="rId1" Target="../media/photo.png"/></Relationships>"#)
            .unwrap();
        zip.start_file("word/media/photo.png", options).unwrap();
        zip.write_all(png).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn recompresses_a_png_and_updates_the_package_references() {
        let dir = temp_dir("docx");
        let input = dir.join("sample.docx");
        let png = noisy_png(900, 700);
        write_docx(&input, &png);

        let report = squeeze_file(&input, Some(&dir), &Options::default()).unwrap();
        assert!(report.output_bytes < report.original_bytes);
        assert_eq!(report.images_seen, 1);
        assert_eq!(report.images_changed, 1);

        let file = File::open(&report.output).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        assert!(archive.by_name("word/media/photo.jpeg").is_ok());
        assert!(archive.by_name("word/media/photo.png").is_err());
        let mut document = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut document)
            .unwrap();
        assert_eq!(document, "<w:document>hello</w:document>");
        let mut rels = String::new();
        archive
            .by_name("word/_rels/document.xml.rels")
            .unwrap()
            .read_to_string(&mut rels)
            .unwrap();
        assert!(rels.contains("../media/photo.jpeg"));
        assert!(!rels.contains("photo.png"));
        assert!(!rels.contains("../media/word/media"));
        let mut types = String::new();
        archive
            .by_name("[Content_Types].xml")
            .unwrap()
            .read_to_string(&mut types)
            .unwrap();
        assert!(types.contains("Extension=\"jpeg\""));
        let _ = fs::remove_dir_all(&dir);
    }

    fn noisy_jpeg(width: u32, height: u32, quality: u8) -> Vec<u8> {
        let mut image = image::RgbImage::new(width, height);
        let mut state = 0x9e37_79b9u32;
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
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
            .encode_image(&image)
            .unwrap();
        bytes
    }

    #[test]
    fn recompresses_a_pdf_image_xobject() {
        use lopdf::{dictionary, Document};

        let dir = temp_dir("pdf");
        let input = dir.join("sample.pdf");
        let jpeg = noisy_jpeg(900, 700, 98);
        let mut document = Document::with_version("1.5");
        let image_id = document.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 900,
                "Height" => 700,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpeg,
        ));
        let content_id = document.add_object(Stream::new(
            Dictionary::new(),
            b"q 450 0 0 350 0 0 cm /Im0 Do Q".to_vec(),
        ));
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => dictionary! {},
            "MediaBox" => vec![0.into(), 0.into(), 450.into(), 350.into()],
            "Resources" => dictionary! {
                "XObject" => dictionary! { "Im0" => image_id },
            },
            "Contents" => content_id,
        });
        let pages_id = document.add_object(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        });
        document
            .get_object_mut(page_id)
            .unwrap()
            .as_dict_mut()
            .unwrap()
            .set("Parent", pages_id);
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        document.save(&input).unwrap();

        let report = squeeze_file(
            &input,
            Some(&dir),
            &Options {
                target_mb: 1.0,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(report.images_seen, 1);
        assert_eq!(report.images_changed, 1);
        assert!(report.output_bytes < report.original_bytes);
        let pages = lopdf::Document::load(&report.output)
            .unwrap()
            .get_pages()
            .len();
        assert_eq!(pages, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_progress_and_stops_when_cancelled() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};

        let dir = temp_dir("progress");
        let input = dir.join("sample.docx");
        write_docx(&input, &noisy_png(900, 700));

        // A full run reports a monotonic 0..=1 progress and ends at 1.0.
        let values = Arc::new(Mutex::new(Vec::new()));
        let recorded = values.clone();
        let report = squeeze_file_with_progress(
            &input,
            Some(&dir),
            &Options::default(),
            &|fraction, _| recorded.lock().unwrap().push(fraction),
            &|| false,
        )
        .unwrap();
        assert!(report.output_bytes < report.original_bytes);
        let values = values.lock().unwrap();
        assert!(!values.is_empty());
        assert_eq!(*values.last().unwrap(), 1.0);
        assert!(values.iter().all(|value| (0.0..=1.0).contains(value)));
        assert!(values.windows(2).all(|pair| pair[1] + 1e-4 >= pair[0]));
        drop(values);
        let _ = fs::remove_file(&report.output);

        // Cancelling after progress starts leaves no output or temp files.
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_on_progress = cancel.clone();
        let result = squeeze_file_with_progress(
            &input,
            Some(&dir),
            &Options::default(),
            &|fraction, _| {
                if fraction >= 0.20 {
                    cancel_on_progress.store(true, Ordering::SeqCst);
                }
            },
            &|| cancel.load(Ordering::SeqCst),
        );
        let error = result.unwrap_err();
        assert!(is_cancelled_error(&error));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn numbers_outputs_without_overwriting_existing_files() {
        let dir = temp_dir("naming");
        let input = dir.join("sample.docx");
        write_docx(&input, &noisy_png(240, 180));

        let first = squeeze_file(&input, Some(&dir), &Options::default()).unwrap();
        assert_eq!(
            first.output.file_name().unwrap().to_str().unwrap(),
            "sample_1.docx"
        );
        let second = squeeze_file(&input, Some(&dir), &Options::default()).unwrap();
        assert_eq!(
            second.output.file_name().unwrap().to_str().unwrap(),
            "sample_2.docx"
        );

        let existing = dir.join("sample_3.docx");
        fs::write(&existing, b"keep me").unwrap();
        let third = squeeze_file(&input, Some(&dir), &Options::default()).unwrap();
        assert_eq!(
            third.output.file_name().unwrap().to_str().unwrap(),
            "sample_4.docx"
        );
        assert_eq!(fs::read(&existing).unwrap(), b"keep me");
        assert!(input.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_the_smallest_result_even_when_the_target_is_unreachable() {
        let dir = temp_dir("unreachable");
        let input = dir.join("sample.docx");
        let mut image = image::RgbaImage::new(700, 600);
        let mut state = 0x51a7_3c29u32;
        for (_, _, pixel) in image.enumerate_pixels_mut() {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (state >> 16) as u8;
            *pixel = image::Rgba([noise, noise.wrapping_mul(3), noise ^ 0x5a, noise | 1]);
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(image.as_raw(), 700, 600, image::ExtendedColorType::Rgba8)
            .unwrap();
        write_docx(&input, &png);

        let report = squeeze_file(
            &input,
            Some(&dir),
            &Options {
                target_mb: 0.1,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(report.output.is_file());
        assert_eq!(report.images_changed, 0);
        assert!(!report.under_target());
        assert!(report.summary().contains("smallest possible result"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn squeezes_a_standalone_png_and_keeps_transparency() {
        let dir = temp_dir("standalone-png");
        let input = dir.join("photo.png");
        let mut image = image::RgbaImage::new(640, 480);
        let mut state = 0x7f4a_7c15u32;
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (state >> 16) as u8;
            *pixel = image::Rgba([noise, noise ^ 0x3c, (x + y) as u8, 128 + (x % 120) as u8]);
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(image.as_raw(), 640, 480, image::ExtendedColorType::Rgba8)
            .unwrap();
        fs::write(&input, &png).unwrap();

        let report = squeeze_file(&input, Some(&dir), &Options::default()).unwrap();
        assert_eq!(
            report.output.file_name().unwrap().to_str().unwrap(),
            "photo_1.png"
        );
        assert!(is_image(&report.output));
        assert_eq!(report.images_seen, 1);
        assert!(report.output_bytes <= report.original_bytes);
        assert!(report.output_bytes < report.original_bytes);
        let decoded = image::open(&report.output).unwrap();
        assert_eq!(decoded.dimensions(), (640, 480));
        assert_eq!(
            decoded.to_rgba8().get_pixel(10, 10),
            image.get_pixel(10, 10)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn squeezes_a_standalone_jpeg_to_the_target() {
        let dir = temp_dir("standalone-jpg");
        let input = dir.join("photo.JPG");
        fs::write(&input, noisy_jpeg(900, 700, 96)).unwrap();

        let report = squeeze_file(
            &input,
            Some(&dir),
            &Options {
                target_mb: 0.25,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(
            report.output.file_name().unwrap().to_str().unwrap(),
            "photo_1.JPG"
        );
        assert!(report.output_bytes < report.original_bytes);
        assert!(report.under_target());
        assert_eq!(report.images_seen, 1);
        assert_eq!(report.images_changed, 1);
        let decoded = image::open(&report.output).unwrap();
        assert!(decoded.dimensions().0 > 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaves_transparent_png_untouched() {
        let dir = temp_dir("transparent");
        let input = dir.join("sample.docx");
        let mut image = image::RgbaImage::new(200, 200);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgba([x as u8, y as u8, 0, (x + y) as u8]);
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(image.as_raw(), 200, 200, image::ExtendedColorType::Rgba8)
            .unwrap();
        write_docx(&input, &png);
        let report = squeeze_file(&input, Some(&dir), &Options::default()).unwrap();
        assert_eq!(report.images_changed, 0);
        assert!(report.output.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
