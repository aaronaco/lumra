//! Keeps Windows' own banners out of sight while ours are on. They all appear in one window, which Windows keeps between them.
//! That window becomes fully transparent and lets the mouse through. Its sounds stay, and every notification still goes into
//! the list. Nothing is written anywhere: when that part of Windows starts anew, its window is as always.
//!
//! Windows has a switch for each app, "Show notification banners" (ShowBanner in the registry of the user). It is only read
//! here, for apps the user wants none from. Writing it did not help: in a test the banners kept coming (tools/test-hush.ps1).
use crate::{cfg, win::wide};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering::*},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::Registry::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::*,
};

const APPS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings";

/// Whose banner a notification gets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Whose {
    Ours,
    Windows,
    Nobody, // the user does not want any from this app
}

/// These keep Windows' banner, because it has buttons that ours cannot show: questions of Windows itself, alarms and calls.
fn theirs(app: &str) -> bool {
    let a = app.to_lowercase();
    ["windows.", "microsoft.windowsalarms_", "microsoft.yourphone_"].iter().any(|p| a.starts_with(p))
}

fn decide(on: bool, app: &str, switch: Option<u32>) -> Whose {
    match switch {
        _ if !on || theirs(app) => Whose::Windows,
        Some(0) => Whose::Nobody,
        _ => Whose::Ours,
    }
}

fn switch(app: &str) -> Option<u32> {
    let (path, mut v, mut n) = (wide(&format!("{APPS}\\{app}")), 0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), w!("ShowBanner"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.is_ok().then_some(v)
}

/// The window of Windows' banners. It has this name on an English Windows, and is not found on others: there both would show.
fn window() -> Option<HWND> {
    unsafe { FindWindowExW(None, None, w!("Windows.UI.Core.CoreWindow"), w!("New notification")) }.ok().filter(|h| !h.is_invalid())
}

/// Windows hides it between two banners in a way of its own.
fn shows(h: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        IsWindowVisible(h).as_bool() && cloaked == 0
    }
}

const LAYER: isize = WS_EX_LAYERED.0 as isize;

fn layered(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) & LAYER != 0 }
}
fn veiled(h: HWND) -> bool {
    let (mut alpha, mut how) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
    unsafe { layered(h) && GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut how)).is_ok() && how.contains(LWA_ALPHA) && alpha == 0 }
}
/// The mouse goes through a window without any opacity by itself.
fn opacity(h: HWND, a: u8) {
    let _ = unsafe { SetLayeredWindowAttributes(h, COLORREF(0), a, LWA_ALPHA) };
}

/// What the window should be, and whether somebody is waiting for it.
static WANT: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// The opacity changes at once. Whether a window can have one at all is a question to that window, and the one of Windows
/// may sleep between two banners: then the answer comes with the next banner. So a thread of its own waits for it.
fn veil(h: HWND, yes: bool) {
    WANT.store(yes, SeqCst);
    if layered(h) {
        if veiled(h) != yes {
            opacity(h, if yes { 0 } else { 255 });
        }
        if yes {
            return;
        }
    } else if !yes {
        return;
    }
    if BUSY.swap(true, SeqCst) {
        return;
    }
    let at = h.0 as isize;
    std::thread::spawn(move || unsafe {
        let h = HWND(at as *mut _);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, if yes { ex | LAYER } else { ex & !LAYER });
        if yes {
            opacity(h, if WANT.load(SeqCst) { 0 } else { 255 });
        }
        BUSY.store(false, SeqCst); // if something else is wanted by now, the next `keep` does it
    });
}

/// Gives that thread a moment, before the program ends.
fn settle() {
    let t = Instant::now();
    while BUSY.load(SeqCst) && t.elapsed() < Duration::from_millis(500) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Does it, or in a copy under test only writes down that it would.
fn hide(yes: bool) {
    if !testing() {
        return window().into_iter().for_each(|h| veil(h, yes));
    }
    let (log, word) = (paper(), if yes { "hidden" } else { "back" });
    if fs::read_to_string(&log).unwrap_or_default().lines().last().unwrap_or("back") != word {
        let _ = fs::File::options().create(true).append(true).open(log).and_then(|mut f| writeln!(f, "{word}"));
    }
}
fn testing() -> bool {
    std::env::var_os("MAC_SHELL_CONFIG").is_some()
}
fn paper() -> PathBuf {
    cfg::dir().join("banners.txt")
}

#[derive(Clone, Copy, PartialEq)]
enum Now {
    Off,
    Wanted, // ours are on, but Windows has not let us read notifications yet, so its own have to stay
    On,
    Theirs(Instant), // on, but the banner that comes now is one of Windows
}

impl Now {
    fn on(self) -> bool {
        matches!(self, Now::On | Now::Theirs(_))
    }
}

/// One thing at a time, from whichever thread.
static NOW: Mutex<Now> = Mutex::new(Now::Off);
static HOOK: AtomicIsize = AtomicIsize::new(0);

/// Windows shows or hides a window without closing it. That is rare, so listening costs nothing. A new window for banners is
/// hidden here before it has a picture.
unsafe extern "system" fn seen(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && window() == Some(h) {
        keep(event == EVENT_OBJECT_CLOAKED);
    }
}

/// Ours are switched on or off, on the thread with the windows. Windows' own only go once ours can take their place, see `begin`.
pub fn want(on: bool) {
    let Ok(mut now) = NOW.lock() else { return };
    if on == (*now != Now::Off) {
        return;
    }
    *now = if on { Now::Wanted } else { Now::Off };
    unsafe {
        if on {
            HOOK.store(SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(seen), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS).0 as isize, Relaxed);
        } else {
            let _ = UnhookWinEvent(HWINEVENTHOOK(HOOK.swap(0, Relaxed) as *mut _));
            hide(false);
            settle();
        }
    }
}

/// Every two seconds, and when Windows' window comes or goes (`gone`).
pub fn keep(gone: bool) {
    let Ok(mut now) = NOW.lock() else { return };
    if let Now::Theirs(t) = *now {
        // It takes a moment until that banner is there.
        if gone || t.elapsed() > Duration::from_secs(4) && !window().is_some_and(shows) {
            *now = Now::On;
        }
    }
    if *now == Now::On {
        hide(true);
    }
}

/// Windows lets us read its notifications.
pub fn begin() {
    let Ok(mut now) = NOW.lock() else { return };
    if *now == Now::Wanted {
        *now = Now::On;
        hide(true);
    }
}

/// It does not, or not any more. Nobody may miss something because of that.
pub fn sorry() {
    let Ok(mut now) = NOW.lock() else { return };
    if now.on() {
        *now = Now::Wanted;
        hide(false);
    }
}

/// For a notification that has just arrived.
pub fn whose(app: &str) -> Whose {
    let Ok(mut now) = NOW.lock() else { return Whose::Windows };
    let w = decide(now.on(), app, if testing() { None } else { switch(app) });
    if w == Whose::Windows && now.on() {
        *now = Now::Theirs(Instant::now());
        hide(false);
    }
    w
}

pub fn on() -> bool {
    NOW.lock().is_ok_and(|n| n.on())
}

/// Windows' own can be seen again, also when nothing is running or after a crash.
pub fn restore() {
    if paper().exists() || !testing() {
        hide(false);
        settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_gets_the_right_banner() {
        assert_eq!(decide(true, "Mail!App", None), Whose::Ours);
        assert_eq!(decide(true, "Mail!App", Some(1)), Whose::Ours);
        assert_eq!(decide(true, "Mail!App", Some(0)), Whose::Nobody, "the user switched them off in Windows");
        for app in ["Windows.SystemToast.Share", "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App", "microsoft.yourphone_8wekyb3d8bbwe!Calling"] {
            assert_eq!(decide(true, app, None), Whose::Windows, "{app} has buttons");
        }
        assert_eq!(decide(false, "Mail!App", None), Whose::Windows, "as long as ours cannot take its place");
        assert_eq!(switch("mac-shell no such app"), None);
    }

    /// With a window of its own that is never shown.
    #[test]
    fn a_window_becomes_a_ghost_and_comes_back() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("Static"), w!("mac-shell ghost"), WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            assert!(!veiled(h) && !shows(h));
            veil(h, false);
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE), ex, "nothing to do");
            // The window lies on this thread and is asked by another one, so it has to listen meanwhile.
            let wait = |yes| {
                let t = Instant::now();
                veil(h, yes);
                assert!(t.elapsed() < Duration::from_millis(100), "it does not wait itself");
                while BUSY.load(SeqCst) && t.elapsed() < Duration::from_secs(5) {
                    let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            wait(true);
            assert!(veiled(h));
            wait(true);
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE), ex | LAYER);
            wait(false);
            assert!(!veiled(h));
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE), ex, "as it was");
            let _ = DestroyWindow(h);
        }
    }
}
