//! What the page shows: the names and pictures of the accounts, and the wallpaper and the way the time is written of the
//! one that is signed in.
//!
//! This runs with more rights than the user has, and the user chooses the files. So a picture must be a normal file on a
//! disk of this PC, and a PNG, JPEG or BMP, which Windows can read itself. Decoders of other programs never run here.
//! (Reading with the user's own rights does not work: the sign-in screen may not ask for them, Windows says 1300.)
use crate::{log, page::{Me, time_format}, win::wide};
use windows::{
    Win32::{
        Storage::FileSystem::GetDriveTypeW,
        System::Registry::*,
    },
    core::*,
};
use std::io::Read;

/// An account that can sign in here.
#[derive(Clone)]
pub struct Account {
    pub sid: String,
    pub name: String,
    pub shown: String, // the name as people read it
    pub pin: bool,     // or a password
}

pub struct Person {
    pub me: Me,
    pub pin: bool,
}

pub struct User {
    pub people: Vec<Person>,
    pub start: usize, // the one that is signed in, or was last
    pub first: bool,  // nobody is signed in yet
    pub known: bool,  // who has a PIN
    pub wall: Option<Vec<u8>>,
    pub clock: String,
}

fn value(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    unsafe { RegGetValueW(root, PCWSTR(wide(key).as_ptr()), PCWSTR(wide(name).as_ptr()), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?])).filter(|s| !s.is_empty())
}

/// Who signed in last.
pub fn last() -> Option<String> {
    value(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\LogonUI", "LastLoggedOnUserSID")
}

/// A picture that Windows itself can read.
fn plain(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG") || b.starts_with(b"\xff\xd8\xff") || b.starts_with(b"BM")
}

/// "C:\\..." on a disk of this PC. Nothing from a network, a stick or a device.
fn local(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\" && unsafe { GetDriveTypeW(PCWSTR(wide(&path[..3]).as_ptr())) } == 3 // DRIVE_FIXED
}

fn read(path: &str) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(Some(path).filter(|p| local(p))?).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > 64 << 20 {
        return None;
    }
    let mut b = Vec::with_capacity(m.len() as usize);
    f.read_to_end(&mut b).ok()?;
    plain(&b).then_some(b)
}

impl User {
    pub fn read(all: &[Account], start: usize, first: bool) -> Self {
        let face = |a: &Account| value(HKEY_LOCAL_MACHINE, &format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{}", a.sid), "Image192").and_then(|p| read(&p));
        let people: Vec<_> = all.iter().map(|a| Person { me: Me { name: a.shown.clone(), face: face(a) }, pin: a.pin }).collect();
        let theirs = |key: &str, name: &str| value(HKEY_USERS, &format!("{}\\Control Panel\\{key}", all[start].sid), name);
        // Before somebody signs in, Windows has not opened their settings. The copy of the wallpaper is where it always is.
        let copy = || value(HKEY_LOCAL_MACHINE, &format!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProfileList\\{}", all[start].sid), "ProfileImagePath").map(|p| p + "\\AppData\\Roaming\\Microsoft\\Windows\\Themes\\TranscodedWallpaper");
        let wall = theirs("Desktop", "WallPaper").or_else(copy);
        let w = wall.as_deref().and_then(read);
        log(format!("wallpaper {} of {}, pictures {} of {}", w.is_some(), wall.is_some(), people.iter().filter(|p| p.me.face.is_some()).count(), people.len()));
        Self { people, start, first, known: true, wall: w, clock: time_format(&crate::clock(theirs("International", "sShortTime"))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_on_this_pc() {
        assert!(plain(b"\x89PNG\r\n") && plain(b"\xff\xd8\xff\xe0") && plain(b"BM12"));
        assert!(!plain(b"") && !plain(b"RIFFxxxxWEBP") && !plain(b"MZ") && !plain(b"<svg"));
        assert!(local("C:\\Windows\\Web\\a.jpg"));
        for p in ["", "C:", "C:\\", "\\\\server\\share\\a.png", "\\\\?\\C:\\a.png", "\\\\.\\PhysicalDrive0", "..\\a.png", "C:a.png", "1:\\a.png", "é:\\a.png"] {
            assert!(!local(p), "{p}");
        }
        assert!(read("C:\\Windows\\System32\\user32.dll").is_none());
    }
}
