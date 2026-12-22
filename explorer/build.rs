//! Embeds the SxS application manifest (with the MSIX identity metadata),
//! VERSIONINFO resources and the application icon into the shell extension.

mod windows_resources {
    include!("../assets/build/windows_resources.rs");
}

use windows_resources::{embed_windows_identity, WinIdentity};

fn main() {
    // Test/example binaries in debug builds must stay ordinary unpackaged
    // processes; only the shipped DLL carries the MSIX identity manifest.
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }
    embed_windows_identity(WinIdentity {
        manifest: "../assets/windows/explorer.manifest",
        description: "FileSqueezer Explorer Context Menu",
        internal_name: "FileSqueezerExplorer.dll",
        original_filename: "FileSqueezerExplorer.dll",
        product: "FileSqueezer",
        company: "Amin Ismayilov",
        icon: Some("../assets/FileSqueezer.ico"),
        bin: None,
    });
}
