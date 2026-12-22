//! Embeds the setup stub's identity (manifest, VERSIONINFO, icon) and packs
//! the application payload into a compressed ZIP inside the binary.

mod windows_resources {
    include!("../assets/build/windows_resources.rs");
}

use std::io::Write;
use std::path::PathBuf;

use windows_resources::{embed_windows_identity, WinIdentity};

const PAYLOAD_FILES: &[(&str, &str)] = &[
    ("FileSqueezer.exe", "../target/release/FileSqueezer.exe"),
    (
        "FileSqueezerExplorer.dll",
        "../explorer/target/release/FileSqueezerExplorer.dll",
    ),
    ("FileSqueezer.msix", "../dist/FileSqueezer.msix"),
    ("FileSqueezer.ico", "../assets/FileSqueezer.ico"),
    ("FileSqueezer.cer", "../assets/windows/FileSqueezer.cer"),
    // Sparse package assets resolved by Explorer relative to the external
    // install location; without them the taskbar button shows a grey tile.
    (
        "Assets/Square44x44Logo.png",
        "../assets/windows/sparse/Assets/Square44x44Logo.png",
    ),
    (
        "Assets/Square150x150Logo.png",
        "../assets/windows/sparse/Assets/Square150x150Logo.png",
    ),
    (
        "Assets/Square310x310Logo.png",
        "../assets/windows/sparse/Assets/Square310x310Logo.png",
    ),
    (
        "Assets/StoreLogo.png",
        "../assets/windows/sparse/Assets/StoreLogo.png",
    ),
];

fn main() {
    embed_windows_identity(WinIdentity {
        manifest: "../assets/windows/setup.manifest",
        description: "FileSqueezer Setup",
        internal_name: "FileSqueezerSetup",
        original_filename: "FileSqueezerSetup.exe",
        product: "FileSqueezer",
        company: "Amin Ismayilov",
        icon: Some("../assets/FileSqueezer.ico"),
        bin: Some("FileSqueezerSetup"),
    });

    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let zip_path = out_dir.join("payload.zip");
    let file = std::fs::File::create(&zip_path).expect("create payload archive");
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(9));

    for (name, relative) in PAYLOAD_FILES {
        let path = manifest_dir.join(relative);
        println!("cargo:rerun-if-changed={}", path.display());
        let data = std::fs::read(&path).unwrap_or_else(|error| {
            panic!(
                "payload file {} is missing ({error}); run scripts\\build-release.ps1",
                path.display()
            )
        });
        writer
            .start_file(*name, options)
            .unwrap_or_else(|error| panic!("cannot add {name} to payload: {error}"));
        writer
            .write_all(&data)
            .unwrap_or_else(|error| panic!("cannot write {name} to payload: {error}"));
    }
    writer.finish().expect("finish payload archive");
}
