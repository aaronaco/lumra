//! Gives `mac-shell.exe` its version and icon.
#[path = "tools/version.rs"]
mod version;

fn main() {
    println!("cargo:rerun-if-changed=tools/version.rs");
    version::put("bins", "mac-shell.exe", "mac-shell", Some("assets/mac-shell.ico"));
}
