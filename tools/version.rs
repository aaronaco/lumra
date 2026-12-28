//! Used by both build.rs: puts the version, the name and the icon into a program, as Windows shows them under Properties, Details.
//! Written by hand, so that nobody needs the resource compiler of the Windows SDK.
use std::{env, fs, path::Path};

fn pad(b: &mut Vec<u8>) {
    b.resize(b.len().next_multiple_of(4), 0);
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// One entry of the version block. The length of a text is counted in letters, that of anything else in bytes.
fn entry(key: &str, value: &[u8], text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend((if text { value.len() / 2 } else { value.len() } as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(wide(key));
    pad(&mut b);
    b.extend(value);
    for i in inside {
        pad(&mut b);
        b.extend(i);
    }
    let n = (b.len() as u16).to_le_bytes();
    b[..2].copy_from_slice(&n);
    b
}

/// One resource in a .res file.
fn resource(kind: u16, id: u16, data: &[u8]) -> Vec<u8> {
    let mut b = vec![];
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(32u32.to_le_bytes()); // the length of this header
    for n in [0xffff, kind, 0xffff, id, 0, 0, 0x1030, 0x0409, 0, 0, 0, 0] {
        b.extend((n as u16).to_le_bytes());
    }
    b.extend(data);
    pad(&mut b);
    b
}

fn version(name: &str, about: &str) -> Vec<u8> {
    let part = |n: &str| env::var(format!("CARGO_PKG_VERSION_{n}")).unwrap().parse::<u32>().unwrap();
    let number = [part("MAJOR") << 16 | part("MINOR"), part("PATCH") << 16];
    let kind = if name.ends_with(".dll") { 2 } else { 1 };
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, number[0], number[1], number[0], number[1], 0x3f, 0, 0x40004, kind, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let texts = [("CompanyName", "Allyn Ralf Ledesma"), ("FileDescription", about), ("FileVersion", &v), ("InternalName", name), ("LegalCopyright", "MIT License"), ("OriginalFilename", name), ("ProductName", "mac-shell"), ("ProductVersion", &v)];
    let texts: Vec<_> = texts.iter().map(|(k, v)| entry(k, &wide(v), true, &[])).collect();
    let language = entry("Translation", &[0x09, 0x04, 0xb0, 0x04], false, &[]);
    entry("VS_VERSION_INFO", &fixed, false, &[entry("StringFileInfo", &[], true, &[entry("040904b0", &[], true, &texts)]), entry("VarFileInfo", &[], true, &[language])])
}

/// The pictures of an .ico file, and the list of them.
fn icon(file: &str) -> Vec<u8> {
    println!("cargo:rerun-if-changed={file}");
    let ico = fs::read(file).unwrap();
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let (mut list, mut out) = (ico[..6].to_vec(), vec![]);
    for n in 0..count {
        let e = &ico[6 + 16 * n as usize..][..16];
        let at = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap()) as usize;
        out.extend(resource(3, n + 1, &ico[at(12)..][..at(8)]));
        list.extend(&e[..12]);
        list.extend((n + 1).to_le_bytes());
    }
    out.extend(resource(14, 1, &list));
    out
}

/// `target` is "bins" or "cdylib", as in Cargo's own names for passing something to the linker.
pub fn put(target: &str, name: &str, about: &str, ico: Option<&str>) {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    let mut b = resource(0, 0, &[]); // every .res file begins with an empty one
    b[24..32].fill(0);
    b[20..24].fill(0);
    b.extend(resource(16, 1, &version(name, about)));
    if let Some(f) = ico {
        b.extend(icon(f));
    }
    let to = Path::new(&env::var("OUT_DIR").unwrap()).join(format!("{name}.res"));
    fs::write(&to, b).unwrap();
    println!("cargo:rustc-link-arg-{target}={}", to.display());
}
