//! The lock screen as on a Mac: the wallpaper, the date, a large glass clock, and your picture and name at the bottom.
//!
//! It is a screen saver, so Windows starts it (mac-shell /s), and Windows keeps the PC locked while it runs. It only shows a
//! picture: any key or click ends it, and then Windows asks for the password. lock.rs starts it and has a way out when it fails.
use crate::{
    bar::draw_battery,
    cfg::{self, Cfg},
    dates,
    gfx::*,
    lock::{self, SC_SCREENSAVE},
    sys,
    win::{Win, attach, create, wide},
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        NetworkManagement::NetManagement::*,
        Security::{Authorization::ConvertSidToStringSidW, *},
        System::{Com::*, Registry::*, SystemInformation::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Set once the screen is really there. lock.rs waits for it.
pub const SHOWN: PCWSTR = w!("Local\\mac-shell lock screen shown");
/// Held for as long as the screen is there.
pub const ALIVE: PCWSTR = w!("Local\\mac-shell lock screen alive");
const HINT: &str = "Press any key to enter your password";

/// Reads a picture and cuts it so that it fills this size, as Windows does with the wallpaper.
fn picture(p: &Path, w: u32, h: u32) -> Result<Vec<u32>> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(p), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&d.GetFrame(0)?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut iw, mut ih) = (0, 0);
        c.GetSize(&mut iw, &mut ih)?;
        let (sw, sh) = fill(iw, ih, w, h);
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&c, sw, sh, WICBitmapInterpolationModeFant)?;
        let mut px = vec![0u32; (w * h) as usize];
        let part = WICRect { X: ((sw - w) / 2) as i32, Y: ((sh - h) / 2) as i32, Width: w as i32, Height: h as i32 };
        s.CopyPixels(&part, w * 4, std::slice::from_raw_parts_mut(px.as_mut_ptr().cast(), px.len() * 4))?;
        Ok(px)
    }
}

/// The smallest size with the same shape that covers `w` x `h`.
fn fill(iw: u32, ih: u32, w: u32, h: u32) -> (u32, u32) {
    let k = (w as f64 / iw.max(1) as f64).max(h as f64 / ih.max(1) as f64);
    (((iw as f64 * k).round() as u32).max(w), ((ih as f64 * k).round() as u32).max(h))
}

fn rgb(p: u32) -> [f32; 3] {
    [(p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32]
}

/// How much of each pixel a shape covers.
struct Mask {
    w: i32,
    h: i32,
    a: Vec<u8>,
}

impl Mask {
    /// One line of text with room for its shadow.
    fn text(g: &Gfx, s: &str, size: f32, weight: i32, room: f32) -> Result<Self> {
        let f = g.font(size, weight)?;
        let (w, h) = ((text_width(g, &f, s)? + 2.0 * room).ceil(), (size * 1.4 + 2.0 * room).ceil());
        let p = g.sprite(w as i32, h as i32, |rt| Ok(text(rt, &f, s, rect(0.0, 0.0, w, h), &brush(rt, rgba(1.0, 1.0, 1.0, 1.0))?, Align::Center)))?;
        let (w, h, a) = p.cover();
        Ok(Self { w, h, a })
    }

    fn disc(r: f32) -> Self {
        let n = (2.0 * r).ceil() as i32;
        let away = |x: i32, y: i32| (x as f32 + 0.5 - r).hypot(y as f32 + 0.5 - r);
        Self { w: n, h: n, a: (0..n * n).map(|i| ((r - away(i % n, i / n) + 0.5).clamp(0.0, 1.0) * 255.0) as u8).collect() }
    }

    fn at(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { 0.0 } else { self.a[(y * self.w + x) as usize] as f32 / 255.0 }
    }

    /// Three box blurs in each direction look like a real soft shadow.
    fn soft(&self, r: i32) -> Self {
        let mut a = self.a.clone();
        for _ in 0..3 {
            line_blur(&mut a, self.w, self.h, 1, self.w, r);
            line_blur(&mut a, self.h, self.w, self.w, 1, r);
        }
        Self { w: self.w, h: self.h, a }
    }
}

/// Averages each pixel with `r` neighbours on both sides, along `rows` lines of `n` pixels.
fn line_blur(a: &mut [u8], n: i32, rows: i32, step: i32, next: i32, r: i32) {
    let mut line = vec![0i32; n as usize];
    for row in 0..rows {
        let i = |x: i32| (row * next + x * step) as usize;
        for x in 0..n {
            line[x as usize] = a[i(x)] as i32;
        }
        let v = |x: i32| if x < 0 || x >= n { 0 } else { line[x as usize] };
        let mut sum: i32 = (-r..=r).map(v).sum();
        for x in 0..n {
            a[i(x)] = (sum / (2 * r + 1)) as u8;
            sum += v(x + r + 1) - v(x - r);
        }
    }
}

/// The wallpaper, very small and soft: the light that comes through the glass of the clock.
struct Light {
    w: i32,
    h: i32,
    px: Vec<[f32; 3]>,
}

impl Light {
    fn new(px: &[u32], w: i32, h: i32) -> Self {
        const N: i32 = 32;
        let (lw, lh) = ((w / N).max(1), (h / N).max(1));
        let small = |x: i32, y: i32| {
            // Every fourth pixel is enough for an average.
            let (mut sum, mut n) = ([0.0; 3], 0.0);
            for j in (y * h / lh..(y + 1) * h / lh).step_by(4) {
                for i in (x * w / lw..(x + 1) * w / lw).step_by(4) {
                    let c = rgb(px[(j * w + i) as usize]);
                    (0..3).for_each(|k| sum[k] += c[k]);
                    n += 1.0;
                }
            }
            // Brighter, more colourful, and then half way to white.
            let c = sum.map(|v| v / f32::max(n, 1.0));
            let grey = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            c.map(|v| ((grey + (v - grey) * 1.25) * 1.25).clamp(0.0, 255.0) * 0.54 + 255.0 * 0.46)
        };
        Self { w: lw, h: lh, px: (0..lw * lh).map(|i| small(i % lw, i / lw)).collect() }
    }

    /// The colour at a place given as a part of the whole, 0 to 1.
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = ((x * self.w as f32 - 0.5).clamp(0.0, self.w as f32 - 1.0), (y * self.h as f32 - 0.5).clamp(0.0, self.h as f32 - 1.0));
        let (i, j) = (x as i32, y as i32);
        let p = |i: i32, j: i32| self.px[(j.min(self.h - 1) * self.w + i.min(self.w - 1)) as usize];
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
        mix(mix(p(i, j), p(i + 1, j), x.fract()), mix(p(i, j + 1), p(i + 1, j + 1), x.fract()), y.fract())
    }
}

struct Page {
    w: i32,
    h: i32,
    px: Vec<u32>,
}

impl Page {
    /// Colours a shape whose middle is at `cx`, `cy`. `ink` gets the pixel of the shape and of the page.
    fn put(&mut self, m: &Mask, cx: f32, cy: f32, part: f32, ink: impl Fn(i32, i32, i32, i32) -> [f32; 3]) {
        let (l, t) = ((cx - m.w as f32 / 2.0).round() as i32, (cy - m.h as f32 / 2.0).round() as i32);
        for y in 0..m.h {
            for x in 0..m.w {
                let (px, py, a) = (l + x, t + y, m.at(x, y) * part);
                if a <= 0.0 || px < 0 || py < 0 || px >= self.w || py >= self.h {
                    continue;
                }
                let o = &mut self.px[(py * self.w + px) as usize];
                let (old, new) = (rgb(*o), ink(x, y, px, py));
                let c = [0, 1, 2].map(|k| (old[k] + (new[k] - old[k]) * a).round().clamp(0.0, 255.0) as u32);
                *o = 0xff000000 | c[0] << 16 | c[1] << 8 | c[2];
            }
        }
    }

    /// White text with a faint shadow, so it can be read on any picture.
    fn white(&mut self, m: &Mask, cx: f32, cy: f32, part: f32, blur: f32, shade: f32) {
        self.put(&m.soft(blur.round() as i32), cx, cy, shade, |_, _, _, _| [0.0; 3]);
        self.put(m, cx, cy, part, |_, _, _, _| [255.0; 3]);
    }
}

/// Who is signed in.
struct Me {
    name: String,
    face: Option<PathBuf>,
}

impl Me {
    fn read() -> Self {
        let user = std::env::var("USERNAME").unwrap_or_default();
        Self { name: full_name(&user).filter(|n| !n.trim().is_empty()).unwrap_or(user), face: face().ok().filter(|p| p.is_file()) }
    }
}

fn full_name(user: &str) -> Option<String> {
    unsafe {
        let mut p = std::ptr::null_mut();
        if NetUserGetInfo(None, PCWSTR(wide(user).as_ptr()), 10, &mut p) != 0 || p.is_null() {
            return None;
        }
        let n = (*(p as *const USER_INFO_10)).usri10_full_name.to_string().ok();
        NetApiBufferFree(Some(p.cast()));
        n
    }
}

/// The account picture, where Windows notes it for its own sign-in screen.
fn face() -> Result<PathBuf> {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t)?;
        let (mut b, mut n) = ([0u64; 32], 0);
        let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(t);
        r?;
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s)?;
        let key = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{}", s.to_string()?);
        let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        lock::read(HKEY_LOCAL_MACHINE, &key, "Image192").map(Into::into).ok_or(E_FAIL.into())
    }
}

/// All screens in one go. The first one gets the clock and your name, the others only the wallpaper.
struct View {
    surf: Surface,
    x: i32,
    y: i32,
    main: (i32, i32), // where the first screen starts in our window
    page: Page,       // the first screen without anything that changes
    light: Light,
    s: f32,
}

fn screens() -> Vec<RECT> {
    unsafe extern "system" fn one(_: HMONITOR, _: HDC, r: *mut RECT, v: LPARAM) -> BOOL {
        unsafe { (*(v.0 as *mut Vec<RECT>)).push(*r) };
        true.into()
    }
    let mut v: Vec<RECT> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut v as *mut _ as isize)) };
    v
}

fn whole() -> (i32, i32, i32, i32) {
    let m = |i| unsafe { GetSystemMetrics(i) };
    (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN))
}

impl View {
    fn new(g: &Gfx, hwnd: HWND, me: &Me) -> Result<Self> {
        let (x, y, w, h) = whole();
        let s = unsafe { GetDpiForSystem() } as f32 / 96.0;
        let surf = Surface::new(g, hwnd, w, h)?;
        let wall = lock::wallpaper();
        let plain = unsafe { GetSysColor(COLOR_DESKTOP) };
        let plain = 0xff000000 | (plain & 255) << 16 | (plain & 0xff00) | plain >> 16 & 255;
        let load = |w: i32, h: i32| {
            let p = wall.as_ref().and_then(|p| picture(p, w as u32, h as u32).ok());
            p.unwrap_or_else(|| vec![plain; (w * h) as usize])
        };
        let mut first = None;
        for r in screens() {
            let (sw, sh) = (r.right - r.left, r.bottom - r.top);
            let px = load(sw, sh);
            surf.canvas().paste(&px, sw, r.left - x, r.top - y);
            if (r.left, r.top) == (0, 0) {
                first = Some(Page { w: sw, h: sh, px }); // the main screen always starts at 0, 0
            }
        }
        let mut page = first.ok_or(E_FAIL)?;
        let light = Light::new(&page.px, page.w, page.h);
        let (cx, bottom) = (page.w as f32 / 2.0, page.h as f32);
        let r = 25.0 * s;
        let disc = Mask::disc(r);
        match me.face.as_ref().and_then(|p| picture(p, disc.w as u32, disc.h as u32).ok()) {
            Some(px) => page.put(&disc, cx, bottom - 141.0 * s, 1.0, |x, y, _, _| rgb(px[(y * disc.w + x) as usize])),
            None => {
                page.put(&disc, cx, bottom - 141.0 * s, 1.0, |_, y, _, _| {
                    let k = y as f32 / disc.h as f32;
                    [150.0 - 43.0 * k, 160.0 - 37.0 * k, 178.0 - 31.0 * k]
                });
                let first: String = me.name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
                page.put(&Mask::text(g, &first, 25.0 * s, 600, 0.0)?, cx, bottom - 141.0 * s, 1.0, |_, _, _, _| [255.0; 3]);
            }
        }
        page.white(&Mask::text(g, &me.name, 16.0 * s, 650, 12.0 * s)?, cx, bottom - 93.0 * s, 1.0, 5.0 * s, 0.35);
        page.white(&Mask::text(g, HINT, 12.0 * s, 500, 12.0 * s)?, cx, bottom - 64.0 * s, 0.75, 4.0 * s, 0.3);
        Ok(Self { surf, x, y, main: (-x, -y), page, light, s })
    }

    /// Draws what changes: the date, the clock, and the battery and network at the top right.
    fn draw(&self, g: &Gfx, date: &str, time: &str, bat: sys::Battery, net: sys::Net) -> Result<()> {
        let s = self.s;
        let mut p = Page { w: self.page.w, h: self.page.h, px: self.page.px.clone() };
        let (cx, w, h) = (p.w as f32 / 2.0, p.w as f32, p.h as f32);
        p.white(&Mask::text(g, date, 28.0 * s, 600, 20.0 * s)?, cx, 0.108 * h, 0.88, 6.0 * s, 0.25);
        let m = Mask::text(g, time, 138.0 * s, 700, 36.0 * s)?;
        let cy = 0.108 * h + 79.0 * s;
        p.put(&m.soft((13.0 * s) as i32), cx, cy, 0.22, |_, _, _, _| [0.0; 3]);
        // The light behind the glass, and a bright rim at the top left and a weaker one at the bottom right.
        let d = s.round().max(1.0) as i32;
        p.put(&m, cx, cy, 1.0, |x, y, px, py| {
            let c = self.light.at(px as f32 / w, py as f32 / h);
            let rim = (m.at(x, y) - m.at(x - d, y - 2 * d)).max(0.0) * 0.75 + (m.at(x, y) - m.at(x + d, y + 2 * d)).max(0.0) * 0.35;
            c.map(|v| v + (255.0 - v) * rim.min(0.9))
        });
        let c = self.surf.canvas();
        c.paste(&p.px, p.w, self.main.0, self.main.1);
        let (sw, sh) = ((170.0 * s).ceil(), (30.0 * s).ceil());
        let status = g.sprite(sw as i32, sh as i32, |rt| {
            let (ink, faint) = (brush(rt, rgba(1.0, 1.0, 1.0, 0.95))?, brush(rt, rgba(1.0, 1.0, 1.0, 0.5))?);
            let sign = match net { sys::Net::Wifi => "\u{E701}", sys::Net::Wired => "\u{E839}", sys::Net::Off => "\u{EB55}" };
            text(rt, &g.icon_font(15.0 * s)?, sign, rect(sw - 24.0 * s, 0.0, sw, sh), if net == sys::Net::Off { &faint } else { &ink }, Align::Center);
            if bat.present {
                draw_battery(g, rt, sw - 62.0 * s, sh / 2.0, s, bat, &ink, &faint, true)?;
                text(rt, &g.font(13.0 * s, 600)?, &format!("{}%", bat.pct), rect(0.0, 0.0, sw - 69.0 * s, sh), &ink, Align::Right);
            }
            Ok(())
        })?;
        c.put(&status, self.main.0 as f32 + w - sw - 16.0 * s, self.main.1 as f32 + 4.0 * s, sw, sh);
        self.surf.present(self.x, self.y, 255)
    }
}

/// The time without AM or PM, as on a Mac, and in 24 hours when the menu bar shows it like that.
fn time_format(bar: &str) -> String {
    let f = bar.replace(['t', 's'], "").trim().trim_end_matches([':', '.']).to_string();
    if f.is_empty() { "h:mm".into() } else { f }
}

struct Curtain {
    gfx: Gfx,
    cfg: Cfg,
    me: Me,
    view: RefCell<View>,
    drawn: RefCell<String>,
    start: Instant,
    dark: Cell<bool>, // the display is off
    over: Cell<bool>,
}

impl Curtain {
    fn refresh(&self) -> Result<()> {
        let or = |v: String, d: &str| if v.trim().is_empty() { d.to_string() } else { v };
        let date = dates::name(&unsafe { GetLocalTime() }, &or(self.cfg.s("bar.clock_date", ""), "ddd MMM d"));
        let time = sys::time(&time_format(&self.cfg.s("bar.clock_time", "h:mm tt")));
        let (bat, net) = (sys::battery(), sys::net());
        let key = format!("{date}|{time}|{bat:?}|{net:?}|{:?}", whole());
        if *self.drawn.borrow() != key {
            self.view.borrow().draw(&self.gfx, &date, &time, bat, net)?;
            *self.drawn.borrow_mut() = key;
        }
        Ok(())
    }

    /// Turns the display off after a while without a key or the mouse, as Windows' own lock screen does.
    fn rest(&self, h: HWND) {
        let limit = self.cfg.n("lock.display_off", 60.0, 0.0, 86400.0) as u32 * 1000;
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let idle = unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) } else { 0 } };
        let idle = idle.min(self.start.elapsed().as_millis() as u32);
        let off = limit > 0 && idle >= limit;
        if off && !self.dark.replace(off) {
            unsafe { DefWindowProcW(h, WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2)) };
        }
        self.dark.set(off);
    }

    fn end(&self, h: HWND, m: u32) {
        // The key or click that started the lock screen must not end it.
        // Closing a window also takes it from the front, which leads here a second time.
        if self.start.elapsed().as_millis() > 400 && !self.over.replace(true) {
            if std::env::var_os("MAC_SHELL_CONFIG").is_some() {
                // For the tests: what ended it. Never which key, and only in a copy with its own settings folder.
                let _ = std::fs::write(cfg::dir().join("ended.txt"), if m == WM_ACTIVATE { "another window" } else if matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) { "a key" } else { "a click" });
            }
            let _ = unsafe { DestroyWindow(h) };
        }
    }
}

/// Keys for the volume and for music do not end the lock screen. A key that is still held down does not either.
fn wakes(key: u32, l: isize) -> bool {
    !(0xAD..=0xB7).contains(&key) && l & 1 << 30 == 0
}

impl Win for Curtain {
    fn msg(&self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match m {
            WM_TIMER => {
                let _ = self.refresh();
                self.rest(h);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if !wakes(w.0 as u32, l.0) => return None,
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => self.end(h, m),
            WM_ACTIVATE if w.0 & 0xffff == 0 => self.end(h, m), // something else came to the front
            WM_SETCURSOR => {
                let _ = unsafe { SetCursor(None) };
            }
            WM_DISPLAYCHANGE => {
                if let Ok(v) = View::new(&self.gfx, h, &self.me) {
                    self.view.replace(v);
                    self.drawn.borrow_mut().clear();
                    let _ = self.refresh();
                }
            }
            WM_SYSCOMMAND if matches!(w.0 as u32 & 0xfff0, SC_SCREENSAVE | SC_CLOSE) => {}
            WM_DESTROY => unsafe { PostQuitMessage(0) },
            _ => return None,
        }
        Some(LRESULT(1))
    }
}

/// mac-shell /s, which is how Windows starts a screen saver.
pub fn run() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _alive = CreateMutexW(None, true, ALIVE)?;
        let gfx = Gfx::new()?;
        let cfg = Cfg::parse(&std::fs::read_to_string(cfg::file()).unwrap_or_else(|_| cfg::DEFAULT.into()));
        gfx.use_font(&cfg.s("look.font", "Inter"));
        let me = Me::read();
        let h = create(w!("mac-shell lock screen"), true)?;
        let view = View::new(&gfx, h, &me)?.into();
        let c = Rc::new(Curtain { gfx, cfg, me, view, drawn: Default::default(), start: Instant::now(), dark: Default::default(), over: Default::default() });
        c.refresh()?;
        attach(h, c);
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        SetTimer(Some(h), 1, 1000, None);
        if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, SHOWN) {
            let _ = SetEvent(e);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wallpaper_always_fills_the_screen() {
        assert_eq!(fill(1920, 1200, 1920, 1200), (1920, 1200));
        assert_eq!(fill(3840, 2160, 1920, 1200), (2133, 1200)); // wider, so the sides are cut
        assert_eq!(fill(1000, 2000, 1920, 1200), (1920, 3840));
        for (w, h) in [(1, 1), (7, 5000), (5000, 7), (0, 0)] {
            let f = fill(w, h, 1920, 1200);
            assert!(f.0 >= 1920 && f.1 >= 1200, "{w} x {h} gives {f:?}");
        }
    }

    #[test]
    fn pictures_are_read() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let px = picture(Path::new("assets/folds-dark.png"), 96, 60).unwrap();
        assert_eq!(px.len(), 96 * 60);
        assert!(px.iter().all(|p| p >> 24 == 255) && px[0] != px[50 * 96]);
        assert!(picture(Path::new("assets/no-such-picture.png"), 96, 60).is_err());
    }

    #[test]
    fn the_clock_has_no_am_or_pm() {
        for (bar, want) in [("h:mm tt", "h:mm"), ("HH:mm", "HH:mm"), ("h:mm:ss tt", "h:mm"), ("tt h.mm", "h.mm"), ("", "h:mm")] {
            assert_eq!(time_format(bar), want, "{bar}");
        }
    }

    #[test]
    fn only_a_new_real_key_ends_it() {
        assert!(wakes(0x20, 0) && wakes(0x41, 1));
        assert!(!wakes(0x41, 1 << 30)); // still held down from the shortcut
        assert!(!wakes(0xAF, 0) && !wakes(0xB3, 0)); // louder, play
    }

    #[test]
    fn shadows_are_soft_and_shapes_round() {
        let d = Mask::disc(20.0);
        assert_eq!((d.at(20, 20), d.at(0, 0), d.at(-1, 5)), (1.0, 0.0, 0.0));
        let mut m = Mask { w: 41, h: 41, a: vec![0; 41 * 41] };
        (15..26).for_each(|y| (15..26).for_each(|x| m.a[y * 41 + x] = 255));
        let s = m.soft(3);
        assert!(s.at(20, 20) > s.at(26, 20) && s.at(26, 20) > s.at(30, 20) && s.at(40, 40) == 0.0);
        assert!((s.at(20, 12) - s.at(12, 20)).abs() < 0.01); // the same in both directions
    }

    #[test]
    fn the_glass_is_brighter_than_what_is_behind_it() {
        let l = Light::new(&vec![0xff204060; 128 * 64], 128, 64);
        let c = l.at(0.5, 0.5);
        assert!(c[0] > 32.0 && c[1] > 64.0 && c[2] > 96.0 && c[2] > c[0], "{c:?}");
        l.at(0.0, 0.0);
        l.at(1.0, 1.0);
    }
}
