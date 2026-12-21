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
//! `*_squeezed` file next to the source (or in the selected output folder).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use image::{DynamicImage, GenericImageView, ImageFormat};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const DEFAULT_TARGET_MB: f64 = 5.0;

/// File types whose embedded pictures can be recompressed safely.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "xlsx", "xlsm", "xltx", "xltm", "docx", "docm", "dotx", "dotm", "pptx", "pptm", "potx", "ppsx",
    "pdf",
];

#[derive(Clone, Debug)]
pub struct Options {
    /// Target size in MiB. The compressor stops at the first quality that
    /// reaches it; if even the lowest quality cannot reach it, the smallest
    /// result is kept and the report says so.
    pub target_mb: f64,
    /// Allow reducing the pixel dimensions of very large pictures when quality
    /// alone cannot reach the target. Off by default because it changes the
    /// picture resolution.
    pub allow_resize: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            target_mb: DEFAULT_TARGET_MB,
            allow_resize: false,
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
                "{} -> {} ({:.1}% smaller). The {} target was not reached; {} of {} picture(s) recompressed. Enable picture resizing for a smaller result.",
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

/// Suggested output path. Existing files are never overwritten; a numeric
/// suffix is added instead.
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
    let mut candidate = parent.join(format!("{stem}_squeezed.{ext}"));
    let mut counter = 2u32;
    while candidate.exists() {
        candidate = parent.join(format!("{stem}_squeezed_{counter}.{ext}"));
        counter += 1;
    }
    candidate
}

pub fn squeeze_file(
    input: &Path,
    output_dir: Option<&Path>,
    options: &Options,
) -> Result<Report, String> {
    if !input.is_file() {
        return Err(format!("File not found: {}", input.display()));
    }
    let ext = extension(input);
    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(format!(
            "Unsupported file type .{ext}. Supported: {}",
            SUPPORTED_EXTENSIONS.join(", ")
        ));
    }

    let original_bytes = fs::metadata(input)
        .map_err(|e| format!("Cannot read {}: {e}", input.display()))?
        .len();
    let target_mb = options.target_mb.max(0.1);
    let target_bytes = (target_mb * 1024.0 * 1024.0).round() as u64;
    let output = suggested_output(input, output_dir);
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }

    let qualities: &[u8] = &[92, 88, 84, 78, 72, 64, 56];
    let dimensions: &[Option<u32>] = if options.allow_resize {
        &[None, Some(3200), Some(2400), Some(1800), Some(1400)]
    } else {
        &[None]
    };

    let mut best: Option<Report> = None;
    let mut last_error: Option<String> = None;

    'outer: for &max_dimension in dimensions {
        for &quality in qualities {
            let temp = temporary_path(&output);
            let result = if ext == "pdf" {
                squeeze_pdf(input, &temp, quality, max_dimension)
            } else {
                squeeze_zip(input, &temp, quality, max_dimension)
            };

            match result {
                Ok((images_seen, images_changed)) => {
                    let output_bytes = fs::metadata(&temp)
                        .map_err(|e| format!("Cannot read the result: {e}"))?
                        .len();
                    let report = Report {
                        input: input.to_path_buf(),
                        output: output.clone(),
                        original_bytes,
                        output_bytes,
                        target_bytes,
                        images_seen,
                        images_changed,
                        quality,
                        max_dimension,
                    };
                    let better = best
                        .as_ref()
                        .map(|current| report.output_bytes < current.output_bytes)
                        .unwrap_or(true);
                    if better {
                        let _ = fs::remove_file(&output);
                        fs::rename(&temp, &output).map_err(|e| {
                            let _ = fs::remove_file(&temp);
                            format!("Cannot write {}: {e}", output.display())
                        })?;
                        best = Some(report.clone());
                    } else {
                        let _ = fs::remove_file(&temp);
                    }
                    if report.output_bytes <= target_bytes {
                        break 'outer;
                    }
                }
                Err(error) => {
                    let _ = fs::remove_file(&temp);
                    last_error = Some(error);
                    // A decoding error at one quality will happen at every
                    // quality, so do not waste time repeating it.
                    break;
                }
            }
        }
    }

    match best {
        Some(report) => Ok(report),
        None => Err(last_error.unwrap_or_else(|| "No picture could be recompressed.".to_string())),
    }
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
) -> Result<(usize, usize), String> {
    let file = File::open(input).map_err(|e| format!("Cannot open {}: {e}", input.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("{} is not a valid Office file: {e}", input.display()))?;

    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("Cannot read an entry from {}: {e}", input.display()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("Cannot read {name}: {e}"))?;
        entries.push((name, data));
    }

    let mut replacements: HashMap<String, String> = HashMap::new();
    let mut media: HashMap<String, Vec<u8>> = HashMap::new();
    let mut images_seen = 0usize;
    let mut images_changed = 0usize;

    for (name, data) in &entries {
        if !is_media_image(name) {
            continue;
        }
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

    let mut writer = ZipWriter::new(BufWriter::new(
        File::create(output).map_err(|e| format!("Cannot create {}: {e}", output.display()))?,
    ));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for (name, data) in entries {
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
            .map_err(|e| format!("Cannot write the result: {e}"))?;
        writer
            .write_all(&data)
            .map_err(|e| format!("Cannot write the result: {e}"))?;
    }
    writer
        .finish()
        .map_err(|e| format!("Cannot finish the result: {e}"))?;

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

fn squeeze_pdf(
    input: &Path,
    output: &Path,
    quality: u8,
    max_dimension: Option<u32>,
) -> Result<(usize, usize), String> {
    let mut document = lopdf::Document::load(input)
        .map_err(|e| format!("Cannot read {} as a PDF: {e}", input.display()))?;
    let ids: Vec<ObjectId> = document.objects.keys().copied().collect();
    let mut images_seen = 0usize;
    let mut images_changed = 0usize;

    for id in ids {
        let Ok(object) = document.get_object_mut(id) else {
            continue;
        };
        let Object::Stream(stream) = object else {
            continue;
        };
        if !is_pdf_image(stream) {
            continue;
        }
        images_seen += 1;
        if optimize_pdf_stream(stream, quality, max_dimension) {
            images_changed += 1;
        }
    }

    let mut file =
        File::create(output).map_err(|e| format!("Cannot create {}: {e}", output.display()))?;
    document
        .save_to(&mut file)
        .map_err(|e| format!("Cannot write {}: {e}", output.display()))?;
    Ok((images_seen, images_changed))
}

fn is_pdf_image(stream: &Stream) -> bool {
    stream
        .dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .map(|name| name == b"Image")
        .unwrap_or(false)
}

fn optimize_pdf_stream(stream: &mut Stream, quality: u8, max_dimension: Option<u32>) -> bool {
    if stream
        .dict
        .get(b"ImageMask")
        .and_then(Object::as_bool)
        .unwrap_or(false)
        || stream.dict.get(b"SMask").is_ok()
        || stream.dict.get(b"Mask").is_ok()
    {
        // Masks and soft masks carry transparency; leave them untouched so
        // the main image and its mask always stay dimensionally compatible.
        return false;
    }
    if stream.dict.get(b"Decode").is_ok() {
        return false;
    }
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
    if width <= 0 || height <= 0 || width as u64 * height as u64 > 80_000_000 {
        return false;
    }

    let filters = stream.filters().unwrap_or_default();
    let has_dct = filters.iter().any(|filter| *filter == b"DCTDecode");
    let only_flate = filters.len() <= 1
        && (filters.is_empty() || filters.first().copied() == Some(b"FlateDecode"));

    let image = if has_dct {
        // Only plain RGB or grayscale JPEGs are re-encoded; CMYK, indexed and
        // ICC-based colour spaces are left exactly as they are.
        match stream.dict.get(b"ColorSpace").and_then(Object::as_name) {
            Ok(name) if name == b"DeviceRGB" || name == b"DeviceGray" => {}
            _ => return false,
        }
        let jpeg = if filters.len() == 1 {
            stream.content.clone()
        } else {
            match stream.decompressed_content_with_limit(128 * 1024 * 1024) {
                Ok(bytes) => bytes,
                Err(_) => return false,
            }
        };
        match image::load_from_memory(&jpeg) {
            Ok(image) => image,
            Err(_) => return false,
        }
    } else if only_flate {
        if stream
            .dict
            .get(b"BitsPerComponent")
            .and_then(Object::as_i64)
            .unwrap_or(8)
            != 8
        {
            return false;
        }
        if !predictor_is_none(stream.dict.get(b"DecodeParms")) {
            return false;
        }
        let color_space = stream
            .dict
            .get(b"ColorSpace")
            .and_then(Object::as_name)
            .unwrap_or(b"");
        let mut pixels = match stream.decompressed_content_with_limit(128 * 1024 * 1024) {
            Ok(bytes) => bytes,
            Err(_) => return false,
        };
        if color_space == b"DeviceRGB" {
            let needed = (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(3);
            if pixels.len() < needed {
                return false;
            }
            pixels.truncate(needed);
            match image::RgbImage::from_raw(width as u32, height as u32, pixels) {
                Some(buffer) => DynamicImage::ImageRgb8(buffer),
                None => return false,
            }
        } else if color_space == b"DeviceGray" {
            let needed = (width as usize).saturating_mul(height as usize);
            if pixels.len() < needed {
                return false;
            }
            pixels.truncate(needed);
            match image::GrayImage::from_raw(width as u32, height as u32, pixels) {
                Some(buffer) => DynamicImage::ImageLuma8(buffer),
                None => return false,
            }
        } else {
            return false;
        }
    } else {
        return false;
    };

    let (image, resized) = match max_dimension {
        Some(limit) if width.max(height) > i64::from(limit) => (
            image.resize(limit, limit, image::imageops::FilterType::Lanczos3),
            true,
        ),
        _ => (image, false),
    };
    let gray = matches!(image, DynamicImage::ImageLuma8(_));
    let (new_width, new_height) = image.dimensions();
    let rgb = image.to_rgb8();
    let mut encoded = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, quality);
    if encoder.encode_image(&DynamicImage::ImageRgb8(rgb)).is_err() {
        return false;
    }
    if !resized && encoded.len() + 64 >= stream.content.len() {
        return false;
    }

    stream.dict.set("Filter", "DCTDecode");
    stream.dict.remove(b"DecodeParms");
    stream
        .dict
        .set("ColorSpace", if gray { "DeviceGray" } else { "DeviceRGB" });
    stream.dict.set("BitsPerComponent", 8i64);
    if resized {
        stream.dict.set("Width", i64::from(new_width));
        stream.dict.set("Height", i64::from(new_height));
    }
    stream.set_content(encoded);
    true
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
                allow_resize: false,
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
