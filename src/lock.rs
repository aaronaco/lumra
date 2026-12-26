//! The lock screen shows the wallpaper, as on a Mac. Windows has its own picture for it and offers a way to set that one.
//! It is set by a short-lived process of its own (mac-shell lock-picture), so the parts of Windows it needs do not stay in memory.
//! The clock and the password box belong to Windows and stay as they are.
use crate::{app::app, cfg};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use windows::{
    Foundation::Uri,
    Storage::StorageFile,
    System::UserProfile::LockScreen,
    Win32::UI::WindowsAndMessaging::*,
    core::*,
};

/// The picture that is on the lock screen because of us, and the one that was there before.
fn note() -> PathBuf {
    cfg::dir().join("lock.txt")
}
fn before() -> PathBuf {
    cfg::dir().join("lock.before")
}

fn wallpaper() -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr().cast()), Default::default()).ok()? };
    let s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?]);
    (!s.is_empty()).then(|| s.into()) // empty for a plain colour
}

/// Changes when another picture is chosen, and also when the same file gets a new picture.
fn stamp(p: &Path) -> String {
    let t = fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs());
    format!("{}|{t}", p.display())
}

/// Gives the lock screen the wallpaper when that is a new one. A picture chosen in Windows' settings stays until then.
pub fn follow() {
    if !app().cfg().b("lock.wallpaper", true) {
        return;
    }
    let Some(now) = wallpaper().map(|p| stamp(&p)) else { return };
    if fs::read_to_string(note()).is_ok_and(|s| s == now) {
        return;
    }
    // A copy with its own settings folder is a test: it only writes down what it would have done.
    if std::env::var_os("MAC_SHELL_CONFIG").is_some() {
        let _ = fs::write(note(), now);
    } else if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).arg("lock-picture").spawn();
    }
}

fn show(p: &Path) -> Result<()> {
    let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(p))?.join()?;
    LockScreen::SetImageFileAsync(&f)?.join()
}

/// C:\Folder\My picture.jpg for file:///C:/Folder/My%20picture.jpg
fn path(u: &Uri) -> Result<PathBuf> {
    let s = Uri::UnescapeComponent(&u.Path()?)?.to_string();
    Ok(s.trim_start_matches('/').replace('/', "\\").into())
}

/// mac-shell lock-picture
pub fn set() -> Result<()> {
    let Some(p) = wallpaper() else { return Ok(()) };
    if !before().exists() {
        let old = LockScreen::OriginalImageFile().and_then(|u| path(&u)).unwrap_or_default();
        fs::write(before(), old.to_string_lossy().as_bytes())?;
    }
    show(&p)?;
    Ok(fs::write(note(), stamp(&p))?)
}

/// mac-shell lock-restore: puts the earlier picture back, or Windows' own when that one is gone.
pub fn restore() -> Result<()> {
    let Ok(old) = fs::read_to_string(before()) else { return Ok(()) };
    let own = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Web\\Screen\\img100.jpg");
    if !Path::new(&old).is_file() || show(Path::new(&old)).is_err() {
        show(&own)?;
    }
    let _ = fs::remove_file(note());
    Ok(fs::remove_file(before())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_picture_in_the_same_file_counts() {
        let f = std::env::temp_dir().join(format!("mac-shell-lock-{}.txt", std::process::id()));
        fs::write(&f, "a").unwrap();
        let a = stamp(&f);
        assert_eq!(a, stamp(&f));
        fs::File::options().write(true).open(&f).unwrap().set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1000)).unwrap();
        assert_ne!(a, stamp(&f));
        fs::remove_file(&f).unwrap();
        assert!(stamp(&f).ends_with("|0"));
    }

    #[test]
    fn addresses_become_paths() {
        let u = |s: &str| path(&Uri::CreateUri(&HSTRING::from(s)).unwrap()).unwrap();
        assert_eq!(u("file:///C:/WINDOWS/Web/Screen/img100.jpg"), Path::new(r"C:\WINDOWS\Web\Screen\img100.jpg"));
        assert_eq!(u("file:///D:/My%20pictures/50%25%20sea.png"), Path::new(r"D:\My pictures\50% sea.png"));
    }
}
