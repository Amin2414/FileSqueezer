//! Generates the Windows icon and the MSIX/logo PNG sizes from
//! `assets/FileSqueezer.png`.
//!
//! Run with: cargo run --release --example make_assets

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use image::imageops::FilterType;
use image::RgbaImage;

fn png_bytes(image: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    use image::ImageEncoder;
    encoder
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .expect("encode png");
    bytes
}

fn resized(source: &RgbaImage, size: u32) -> RgbaImage {
    if source.width() == size && source.height() == size {
        return source.clone();
    }
    image::imageops::resize(source, size, size, FilterType::Lanczos3)
}

fn bmp_icon_entry(image: &RgbaImage) -> Vec<u8> {
    let width = image.width();
    let height = image.height();
    let mut bytes = Vec::new();
    // BITMAPINFOHEADER
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(width as i32).to_le_bytes());
    bytes.extend_from_slice(&((height * 2) as i32).to_le_bytes()); // XOR + AND
    bytes.extend_from_slice(&1u16.to_le_bytes()); // planes
    bytes.extend_from_slice(&32u16.to_le_bytes()); // bit count
    bytes.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    bytes.extend_from_slice(&(width * height * 4).to_le_bytes());
    bytes.extend_from_slice(&[0u8; 16]); // rest of header

    // XOR mask, bottom-up BGRA.
    for y in (0..height).rev() {
        for x in 0..width {
            let pixel = image.get_pixel(x, y);
            bytes.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    // AND mask, 1 bit per pixel, rows padded to 4 bytes.
    let row_bytes = ((width + 31) / 32) * 4;
    let mask = vec![0u8; (row_bytes * height) as usize];
    bytes.extend_from_slice(&mask);
    bytes
}

fn write_ico(path: &PathBuf, source: &RgbaImage) {
    let sizes: &[u32] = &[16, 24, 32, 48, 64, 128, 256];
    let mut entries: Vec<(u32, Vec<u8>, bool)> = Vec::new();
    for &size in sizes {
        let image = resized(source, size);
        if size <= 48 {
            entries.push((size, bmp_icon_entry(&image), false));
        } else {
            entries.push((size, png_bytes(&image), true));
        }
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&0u16.to_le_bytes()); // reserved
    bytes.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * entries.len() as u32;
    for (size, data, _) in &entries {
        let dimension = if *size >= 256 { 0u8 } else { *size as u8 };
        bytes.push(dimension);
        bytes.push(dimension);
        bytes.push(0); // color count
        bytes.push(0); // reserved
        bytes.extend_from_slice(&1u16.to_le_bytes()); // planes
        bytes.extend_from_slice(&32u16.to_le_bytes()); // bit count
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data, _) in &entries {
        bytes.extend_from_slice(data);
    }
    let mut file = BufWriter::new(File::create(path).expect("create ico"));
    file.write_all(&bytes).expect("write ico");
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let source = image::open(assets.join("FileSqueezer.png")).expect("logo");
    let source = source.to_rgba8();

    write_ico(&assets.join("FileSqueezer.ico"), &source);

    let msix_assets = assets.join("windows").join("sparse").join("Assets");
    fs::create_dir_all(&msix_assets).expect("msix assets dir");
    for (name, size) in [
        ("Square44x44Logo.png", 44u32),
        ("Square150x150Logo.png", 150),
        ("StoreLogo.png", 50),
        ("Square310x310Logo.png", 310),
        ("Wide310x150Logo.png", 0),
    ] {
        if size == 0 {
            // Wide tile not used by the manifest; skip.
            continue;
        }
        let image = resized(&source, size);
        fs::write(msix_assets.join(name), png_bytes(&image)).expect("write logo");
    }
    // Keep a 256px copy for documentation / Setup logo.
    let image = resized(&source, 256);
    fs::write(assets.join("FileSqueezer256.png"), png_bytes(&image)).expect("write logo 256");
    println!("assets written");
}
