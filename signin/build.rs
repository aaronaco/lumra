//! Gives `signin.exe` its manifest, and both files their version.
#[path = "../tools/version.rs"]
mod version;

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=../tools/version.rs");
    println!("cargo:rerun-if-changed=signin.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}\\signin.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO"); // it is in there already
    version::put("bins", "signin.exe", "Lumra Sign-in setup", Some("../assets/lumra.ico"));
    version::put("cdylib", "lumra_signin.dll", "Lumra sign-in page", None);
}
