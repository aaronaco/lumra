//! Our own full-screen window over Windows' sign-in screen, on a thread of its own.
use crate::{HERE, log};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst},
};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::{GetModuleHandleW, GetProcAddress}, Threading::GetCurrentThreadId}, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}},
    core::*,
};

/// What is typed. Wiped as soon as Windows has it.
static TYPED: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static NOTE: Mutex<String> = Mutex::new(String::new());
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
/// Enter was pressed and Windows has not asked for it yet.
pub static SEND: AtomicBool = AtomicBool::new(false);
/// Esc was pressed: until this sign-in screen ends, only Windows' own is there.
pub static AWAY: AtomicBool = AtomicBool::new(false);
/// Tells Windows to ask our provider again.
static ASK: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

pub fn wipe(v: &mut Vec<u16>) {
    v.iter_mut().for_each(|c| unsafe { std::ptr::write_volatile(c, 0) });
    v.clear();
}

pub fn take() -> Vec<u16> {
    let mut t = TYPED.lock().unwrap();
    let v = t.clone();
    wipe(&mut t);
    v
}

pub fn on_enter(f: Box<dyn Fn() + Send>) {
    *ASK.lock().unwrap() = Some(f);
}

pub fn note(s: &str) {
    *NOTE.lock().unwrap() = s.into();
    let h = HWND(WINDOW.load(SeqCst) as *mut _);
    if !h.is_invalid() {
        let _ = unsafe { InvalidateRect(Some(h), None, false) };
    }
}

pub fn show(owner: HWND) {
    if AWAY.load(SeqCst) || STARTED.swap(true, SeqCst) {
        return;
    }
    let owner = owner.0 as isize;
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| run(HWND(owner as *mut _)));
        log(format!("overlay ended: {:?}", r.map(|r| r.map_err(|e| e.code()))));
        WINDOW.store(0, SeqCst);
        STARTED.store(false, SeqCst);
    });
}

pub fn hide() {
    let h = WINDOW.load(SeqCst);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn run(owner: HWND) -> Result<()> {
    unsafe {
        let hi = HINSTANCE(HERE.load(SeqCst) as *mut _);
        let class = w!("mac-signin");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        // Three ways to try: a window of its own, one that belongs to Windows' window, and one inside it.
        let how = crate::setting("how.txt");
        let (own, style) = match how.as_str() {
            "alone" => (None, WS_POPUP),
            "inside" => ((!owner.is_invalid()).then_some(owner), WS_CHILD),
            _ => ((!owner.is_invalid()).then_some(owner), WS_POPUP),
        };
        let top = if style == WS_CHILD { WINDOW_EX_STYLE(0) } else { WS_EX_TOPMOST | WS_EX_TOOLWINDOW };
        let win = CreateWindowExW(top, class, w!("mac-signin"), style | WS_VISIBLE, 0, 0, w, h, own, None, Some(hi), None)?;
        let _ = SetWindowPos(win, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        WINDOW.store(win.0 as isize, SeqCst);
        // The keyboard belongs to the window in front, which lives on another thread of LogonUI.
        let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let joined = front != 0 && front != me && windows::Win32::System::Threading::AttachThreadInput(me, front, true).as_bool();
        let a = SetForegroundWindow(win).as_bool();
        let f = SetFocus(Some(win)).is_ok();
        if joined {
            let _ = windows::Win32::System::Threading::AttachThreadInput(me, front, false);
        }
        log(format!("overlay \"{how}\" {w} x {h}, owner {}, in front {a}, focus {f}, really in front {}", own.is_some(), GetForegroundWindow() == win));
        SetTimer(Some(win), 1, 500, None);
        SetTimer(Some(win), 2, 2000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Ok(())
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_CHAR => {
                let c = w.0 as u16;
                match c {
                    27 => {
                        log("Esc: back to Windows' own sign-in");
                        wipe(&mut TYPED.lock().unwrap());
                        AWAY.store(true, SeqCst);
                        if let Some(f) = &*ASK.lock().unwrap() {
                            f();
                        }
                        let _ = DestroyWindow(h);
                    }
                    8 => drop(TYPED.lock().unwrap().pop()),
                    13 => {
                        SEND.store(true, SeqCst);
                        note("...");
                        if let Some(f) = &*ASK.lock().unwrap() {
                            f();
                        }
                    }
                    c if c >= 32 => TYPED.lock().unwrap().push(c),
                    _ => {}
                }
                let _ = InvalidateRect(Some(h), None, false);
                LRESULT(0)
            }
            WM_TIMER if w.0 == 2 => {
                let _ = KillTimer(Some(h), 2);
                crate::lived();
                list();
                LRESULT(0)
            }
            WM_TIMER => {
                // Windows sometimes puts its own window in front again after ours came.
                if GetForegroundWindow() != h {
                    let _ = SetForegroundWindow(h);
                    let _ = SetFocus(Some(h));
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                paint(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// Writes down which windows are on this desktop, from the top. "band" is the layer that Windows puts them in.
unsafe fn list() {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let mut c = [0u16; 80];
                let n = GetClassNameW(h, &mut c) as usize;
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                type Band = unsafe extern "system" fn(HWND, *mut u32) -> BOOL;
                let mut band = u32::MAX;
                if let Some(f) = GetModuleHandleW(w!("user32.dll")).ok().and_then(|m| GetProcAddress(m, s!("GetWindowBand"))) {
                    let _ = std::mem::transmute::<_, Band>(f)(h, &mut band);
                }
                log(format!("  window {} of {pid}, band {band}, {},{} to {},{}", String::from_utf16_lossy(&c[..n]), r.left, r.top, r.right, r.bottom));
            }
        }
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
}

/// Only a test picture: a colour, a line of text and one dot for each character.
unsafe fn paint(h: HWND) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let b = CreateSolidBrush(COLORREF(0x6B2A4B));
        FillRect(dc, &r, b);
        let _ = DeleteObject(b.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xFFFFFF));
        let f = CreateFontW(48, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(dc, f.into());
        // Not DrawTextW: that crashed the sign-in screen, in user32.dll.
        SetTextAlign(dc, TA_CENTER);
        let line = |s: &str, y: i32| {
            let t: Vec<u16> = s.encode_utf16().collect();
            let _ = TextOutW(dc, r.right / 2, y, &t);
        };
        line("mac-signin test", r.bottom / 4);
        line(&"\u{2022}".repeat(TYPED.lock().unwrap().len()), r.bottom * 3 / 4);
        line(&NOTE.lock().unwrap(), r.bottom * 3 / 4 + 80);
        SelectObject(dc, old);
        let _ = DeleteObject(f.into());
        let _ = EndPaint(h, &p);
    }
}
