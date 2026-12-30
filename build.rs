//! Gives `lumra.exe` its version and icon.
#[path = "tools/version.rs"]
mod version;

fn main() {
    println!("cargo:rerun-if-changed=tools/version.rs");
    version::put("bins", "lumra.exe", "Lumra", Some("assets/lumra.ico"));
}
