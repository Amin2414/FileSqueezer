//! Embeds the application manifest (including the MSIX identity metadata for
//! Explorer integration), VERSIONINFO resources and icon into FileSqueezer.exe.

mod windows_resources {
    include!("assets/build/windows_resources.rs");
}

use windows_resources::{embed_windows_identity, WinIdentity};

fn main() {
    embed_windows_identity(WinIdentity {
        manifest: "assets/windows/app.manifest",
        description: "FileSqueezer",
        internal_name: "FileSqueezer",
        original_filename: "FileSqueezer.exe",
        product: "FileSqueezer",
        company: "Amin Ismayilov",
        icon: Some("assets/FileSqueezer.ico"),
        bin: Some("FileSqueezer"),
    });
}
