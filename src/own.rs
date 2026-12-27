//! What our own windows have in common. Each is a program of its own ("mac-shell settings"): closed it costs nothing, and
//! for the dock and Alt+Tab it is an app like any other.
use crate::{
    app::{self, App},
    apps,
    cfg::Cfg,
    gfx::*,
    glass::{Compose, Glass},
    menu::Menu,
    win::*,
};
use std::{
    cell::{Cell, Ref, RefCell},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::*, Gdi::*},
        System::Ole::OleInitialize,
        UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::Vector2;

pub struct Own {
    pub id: &'static str, // how the dock and the list of apps know it
    pub name: &'static str,
    pub word: &'static str, // starts it: mac-shell settings
    pub many: bool,         // each start opens another window. For the dock they are one app all the same
}

pub const SETTINGS: Own = Own { id: "mac-shell:settings", name: "Desktop Settings", word: "settings", many: false };
pub const ACTIVITY: Own = Own { id: "mac-shell:activity", name: "Activity Monitor", word: "activity", many: false };
pub const FINDER: Own = Own { id: "mac-shell:finder", name: "Finder", word: "finder", many: true };
pub const ALL: [&Own; 3] = [&SETTINGS, &ACTIVITY, &FINDER];

/// Written on each of these windows: its place in ALL, from 1. The title can be the name of a folder or file.
const KIND: PCWSTR = w!("mac-shell own");

pub fn by_id(id: &str) -> Option<&'static Own> {
    ALL.into_iter().find(|o| o.id == id)
}

impl Own {
    /// Its window, or the one in front when there are several.
    pub fn find(&self) -> Option<HWND> {
        windows().find(|w| w.1.id == self.id).map(|w| w.0)
    }

    /// Opens the window, or brings it to the front. `what` is for the window: a page of the settings.
    pub fn open(&self, what: usize) {
        if !self.many && self.already(what) {
            return;
        }
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        if let Ok(e) = std::env::current_exe() {
            let _ = std::process::Command::new(e).arg(self.word).args((!self.many).then(|| what.to_string())).spawn();
        }
    }

    /// Brings the window to the front if it is open.
    pub fn already(&self, what: usize) -> bool {
        let Some(h) = self.find() else { return false };
        let _ = unsafe { PostMessageW(Some(h), crate::COMMAND, WPARAM(1), LPARAM(what as isize)) };
        if !hand(26, h) {
            apps::activate(h);
        }
        true
    }
}

/// Lets the desktop bring a window of ours to the front (26) or minimise it (27), because the dock and its animation are there.
fn hand(what: usize, h: HWND) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        FindWindowW(w!("MacShellWindow"), crate::MAIN).is_ok_and(|m| PostMessageW(Some(m), crate::COMMAND, WPARAM(what), LPARAM(h.0 as isize)).is_ok())
    }
}

/// Which of our own windows this is. They want to be asked before they are minimised.
pub fn of(h: HWND) -> Option<&'static Own> {
    ALL.get((unsafe { GetPropW(h, KIND) }.0 as usize).wrapping_sub(1)).copied()
}

/// All of them that are open, the one in front first.
fn windows() -> impl Iterator<Item = (HWND, &'static Own)> {
    let mut last = None;
    let all = std::iter::from_fn(move || {
        last = unsafe { FindWindowExW(None, last, w!("MacShellWindow"), None) }.ok();
        last
    });
    all.filter_map(|h| Some((h, of(h)?)))
}

/// Closes them, when the desktop is quit.
pub fn close_all() {
    for h in windows().map(|w| w.0).collect::<Vec<_>>() {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// The shared state with only what a window of its own needs.
fn install(gfx: Gfx, compose: Compose, scale: f32, main: HWND) -> &'static App {
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let a = app::install(App {
        gfx,
        compose,
        cfg: RefCell::new(Rc::new(Cfg::load())),
        scale,
        sw,
        sh,
        main,
        active: Default::default(),
        catalog: Default::default(),
        cpu: Default::default(),
        sliding: Default::default(),
        trying: Default::default(),
        look: Default::default(),
        power_drops: Default::default(),
        menu: Default::default(),
        bar: Default::default(),
        dock: Default::default(),
        search: Default::default(),
        control: Default::default(),
        center: Default::default(),
        ask: Default::default(),
        island: Default::default(),
        genie: Default::default(),
    });
    a.gfx.use_font(&a.cfg().s("look.font", "Inter"));
    a
}

/// The corners of a window.
pub const CORNER: f32 = 22.0;

/// The window itself: a picture with glass behind it, which is a window of its own.
pub struct Frame {
    pub hwnd: HWND,
    pub glass: Glass,
    surf: RefCell<Surface>,
    pub active: Cell<bool>,
    pub solid: Cell<bool>, // drawn without glass, on its way into the dock and back
    size: Cell<(i32, i32)>, // in pixels
    least: Option<(f32, f32)>, // None: always the same size
    before: Cell<Option<RECT>>, // where it was before it filled the screen
}

/// What the frame has to know from the window in it.
pub trait Inside {
    fn frame(&self) -> &Frame;
    fn render(&self) -> Result<()>;
    /// Whether the window can be moved by this place.
    fn grip(&self, x: f32, y: f32) -> bool;
    /// It came to the front.
    fn front(&self) {
        let _ = self.render();
    }
    /// It has another size, and is drawn next.
    fn resized(&self) {}
}

/// How close to the edge the mouse can change the size.
const EDGE: f32 = 5.0;

impl Frame {
    /// Prepares the program and makes its window, which is not shown yet. With `least`, the size can be changed.
    pub fn new(o: &Own, w: f32, h: f32, least: Option<(f32, f32)>) -> Result<Self> {
        unsafe {
            OleInitialize(None)?;
            let compose = Compose::new()?;
            let gfx = Gfx::new()?;
            let scale = GetDpiForSystem() as f32 / 96.0;
            let glass = Glass::new(&compose)?;
            let _ = SetWindowPos(glass.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let (w, h) = ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
            let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, ((GetSystemMetrics(SM_CYSCREEN) - h) as f32 * 0.42) as i32);
            // The glass owns the window, so the two always stay together, the window in front.
            let hwnd = create_app(PCWSTR(wide(o.name).as_ptr()), glass.hwnd, x, y)?;
            let kind = ALL.iter().position(|a| a.id == o.id).map_or(0, |i| i + 1);
            SetPropW(hwnd, KIND, Some(HANDLE(kind as *mut _)))?;
            let a = install(gfx, compose, scale, hwnd);
            let _ = a.menu.set(Menu::new(&a.compose)?);
            glass.place(x, y, w, h, CORNER * scale)?;
            let surf = RefCell::new(Surface::new(&a.gfx, hwnd, w, h)?);
            Ok(Self { hwnd, glass, surf, active: Cell::new(true), solid: Default::default(), size: Cell::new((w, h)), least, before: Default::default() })
        }
    }

    pub fn corner(&self) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        (r.left, r.top)
    }

    pub fn surf(&self) -> Ref<'_, Surface> {
        self.surf.borrow()
    }

    pub fn present(&self) -> Result<()> {
        let (x, y) = self.corner();
        self.surf().present(x, y, 255)
    }

    /// The size before scaling.
    pub fn size(&self) -> (f32, f32) {
        let (s, (w, h)) = (app::app().scale, self.size.get());
        (w as f32 / s, h as f32 / s)
    }

    /// The green button: fills the free part of the screen, or goes back.
    pub fn zoom(&self) {
        if self.least.is_none() {
            return;
        }
        let (mut now, room) = (RECT::default(), self.room());
        let _ = unsafe { GetWindowRect(self.hwnd, &mut now) };
        // Only from there it goes back: the user may have changed the size again since.
        let r = match self.before.get() {
            Some(r) if now == room => r,
            _ => {
                self.before.set(Some(now));
                room
            }
        };
        let _ = unsafe { SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// The part of the screen that the bar and the dock leave free.
    fn room(&self) -> RECT {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m) };
        m.rcWork
    }

    /// Which edge or corner this place is, when the size can be changed.
    fn edge(&self, x: f32, y: f32) -> Option<u32> {
        self.least?;
        let (w, h) = self.size();
        // A corner is round, so it reaches a little further.
        let near = |k: f32| (x < k, x >= w - k, y < k, y >= h - k);
        let (l, r, t, b) = near(EDGE);
        let (cl, cr, ct, cb) = near(EDGE * 2.0);
        Some(match () {
            _ if ct && cl && (t || l) => HTTOPLEFT,
            _ if ct && cr && (t || r) => HTTOPRIGHT,
            _ if cb && cl && (b || l) => HTBOTTOMLEFT,
            _ if cb && cr && (b || r) => HTBOTTOMRIGHT,
            _ if l => HTLEFT,
            _ if r => HTRIGHT,
            _ if t => HTTOP,
            _ if b => HTBOTTOM,
            _ => return None,
        })
    }

    /// Takes over the size that the window has now. True when it is another one.
    fn fit(&self) -> bool {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 1 || h < 1 || (w, h) == self.size.get() {
            return false;
        }
        let a = app::app();
        let Ok(s) = Surface::new(&a.gfx, self.hwnd, w, h) else { return false };
        *self.surf.borrow_mut() = s;
        self.size.set((w, h));
        self.glass.place(r.left, r.top, w, h, CORNER * a.scale).is_ok()
    }

    /// Shows the window and stays until it is closed.
    pub fn run(&self) {
        unsafe {
            self.glass.show(true);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Minimises one of our windows into the dock. The glass is a window of its own and stays behind, so the picture for the
/// animation is drawn without it.
pub fn minimise(me: &dyn Inside) {
    let f = me.frame();
    f.solid.set(true);
    let _ = me.render();
    if !hand(27, f.hwnd) {
        let _ = unsafe { ShowWindow(f.hwnd, SW_MINIMIZE) };
    }
}

/// The messages that are about the frame. None: this one is not.
pub fn msg(me: &dyn Inside, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<Option<LRESULT>> {
    let f = me.frame();
    let s = app::app().scale;
    unsafe {
        match m {
            WM_NCHITTEST => {
                let p = f.corner();
                let (x, y) = ((lo(l) - p.0) as f32 / s, (hi(l) - p.1) as f32 / s);
                let hit = f.edge(x, y).unwrap_or(if me.grip(x, y) { HTCAPTION } else { HTCLIENT });
                return Some(Some(LRESULT(hit as isize)));
            }
            WM_NCLBUTTONDBLCLK if w.0 == HTCAPTION as usize => {
                f.zoom();
                return Some(Some(LRESULT(0)));
            }
            WM_GETMINMAXINFO => {
                if let Some((w, h)) = f.least {
                    (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (w * s) as i32, y: (h * s) as i32 };
                    return Some(Some(LRESULT(0)));
                }
            }
            WM_WINDOWPOSCHANGED => {
                let p = f.corner();
                if !IsIconic(h).as_bool() {
                    if f.least.is_some() && f.fit() {
                        me.resized(); // and WM_SIZE comes next, which draws it
                    } else {
                        let _ = f.glass.go(p.0, p.1);
                    }
                }
            }
            WM_SYSCOMMAND if w.0 as u32 & 0xfff0 == SC_MINIMIZE => {
                minimise(me);
                return Some(Some(LRESULT(0)));
            }
            WM_SIZE => {
                f.glass.show(w.0 as u32 != SIZE_MINIMIZED);
                if w.0 as u32 != SIZE_MINIMIZED {
                    f.solid.set(false);
                    let _ = me.render();
                }
            }
            WM_ACTIVATE => {
                let now = w.0 & 0xffff != 0;
                if now {
                    let _ = SetWindowPos(f.glass.hwnd, Some(h), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                }
                // Our own list of choices does not count as another window.
                if (now || HWND(l.0 as *mut _) != app::app().menu().hwnd) && f.active.replace(now) != now {
                    if now { me.front() } else { drop(me.render()) }
                }
            }
            _ => return None,
        }
    }
    Some(None)
}

/// The three buttons of a window, grey while another window is in front. The third one only `grows` some windows.
pub fn lights(rt: &ID2D1RenderTarget, s: f32, light: bool, active: bool, over: bool, grows: bool) -> Result<()> {
    let dot = |x: f32, r: f32| D2D1_ELLIPSE { point: Vector2 { X: x * s, Y: 22.0 * s }, radiusX: r * s, radiusY: r * s };
    let dark = |v: f32| brush(rt, rgba(0.0, 0.0, 0.0, v));
    let off = brush(rt, App::ink_on(light, 0.16))?;
    unsafe {
        for (i, col) in [[1.0, 0.37, 0.34], [1.0, 0.74, 0.18], [0.16, 0.79, 0.26]].into_iter().enumerate().take(if grows { 3 } else { 2 }) {
            let x = 22.0 + 20.0 * i as f32;
            if active || over {
                rt.FillEllipse(&dot(x, 6.5), &brush(rt, rgba(col[0], col[1], col[2], 1.0))?);
                rt.DrawEllipse(&dot(x, 6.2), &dark(0.14)?, 0.7 * s, None);
            } else {
                rt.FillEllipse(&dot(x, 6.5), &off);
            }
            if over {
                let p = |dx: f32, dy: f32| Vector2 { X: (x + dx) * s, Y: (22.0 + dy) * s };
                let b = dark(0.55)?;
                if i == 0 {
                    rt.DrawLine(p(-2.4, -2.4), p(2.4, 2.4), &b, 1.2 * s, None);
                    rt.DrawLine(p(2.4, -2.4), p(-2.4, 2.4), &b, 1.2 * s, None);
                } else {
                    rt.DrawLine(p(-3.2, 0.0), p(3.2, 0.0), &b, 1.3 * s, None);
                }
                if i == 2 {
                    rt.DrawLine(p(0.0, -3.2), p(0.0, 3.2), &b, 1.3 * s, None);
                }
            }
        }
        if !grows {
            rt.FillEllipse(&dot(62.0, 6.5), &off);
        }
    }
    Ok(())
}
