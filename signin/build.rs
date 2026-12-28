//! Gives `signin.exe` its manifest.
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=signin.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}\\signin.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO"); // it is in there already
}
