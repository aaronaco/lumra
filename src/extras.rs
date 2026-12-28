//! The icons of other programs in the menu bar, between the Dynamic Island and our own symbols, as menu bar extras on a
//! Mac. A chevron shows and hides the ones that are not always there. Where they come from: tray.rs.
use crate::{
    app::app,
    apps::Pixels,
    bar::{Bar, Zone, close_all},
    cfg::{self, Cfg},
    gfx::*,
    menu::Item,
    signs,
    tray::{self, Act, Button, Icon},
    win::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        System::Threading::GetCurrentProcessId,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::Vector2;

const REST: usize = 50; // timers of the bar's window: the mouse rests on an icon
const SOON: usize = 51; // icons changed, but the bar was drawn only a moment ago

const ICON: f32 = 16.0;
const WIDE: f32 = 26.0; // from one icon to the next
const TIGHT: f32 = 21.0; // the same when many have to fit
const MORE: f32 = 20.0; // the chevron
const MANY: usize = 5; // icons that are always there
const ISLAND: f32 = 100.0; // half of the island with a song, and a little room

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Icon(u32),
    More,
}

/// Where everything is, from left to right.
#[derive(Default, PartialEq, Debug)]
struct Plan {
    spots: Vec<(f32, f32, Spot)>,
    rest: usize, // icons that are not always there
}

/// `all` are the icons, and whether each may always be there. They end at `to` and reach at most to `from`. The chevron
/// keeps its place when it is clicked, and so do the icons to its right.
fn plan(all: &[(u32, bool)], open: bool, from: f32, to: f32, s: f32) -> Plan {
    let room = (to - from) / s;
    if all.is_empty() || room < MORE {
        return Plan::default();
    }
    let (kept, mut rest): (Vec<(u32, bool)>, Vec<_>) = all.iter().copied().partition(|i| i.1);
    let shown = kept.len().min(MANY).min(((room - MORE) / WIDE) as usize);
    rest.splice(0..0, kept[shown..].iter().copied()); // the user wants to see those, so they come first
    let (mut x, mut spots) = (to, vec![]);
    let mut put = |spot, w: f32| {
        spots.push((x - w * s, x, spot));
        x -= w * s;
    };
    kept[..shown].iter().rev().for_each(|i| put(Spot::Icon(i.0), WIDE));
    put(Spot::More, MORE);
    let left = room - MORE - shown as f32 * WIDE;
    if open && left >= TIGHT {
        let fit = rest.len().min((left / TIGHT) as usize);
        rest[..fit].iter().for_each(|i| put(Spot::Icon(i.0), (left / fit as f32).min(WIDE)));
    }
    spots.reverse();
    Plan { spots, rest: rest.len() }
}

/// The programs whose icons stay behind the chevron. A slash cannot be part of a file name.
fn behind(c: &Cfg) -> Vec<String> {
    c.s("bar.tray_hide", "").split('/').map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect()
}

fn turned(mut v: Vec<String>, name: &str) -> String {
    match v.iter().position(|n| n == name) {
        Some(i) => drop(v.remove(i)),
        None => v.push(name.into()),
    }
    v.join(" / ")
}

/// Whether the icons are wanted, and whether we may take them. The window for them changes things for the whole PC, so a
/// copy with its own settings folder, which is a test, needs one more line in them.
fn wanted(c: &Cfg, test: bool) -> (bool, bool) {
    (c.b("bar.tray", false), !test || c.b("bar.tray_test", false))
}

/// Follows the settings. Also a good moment to look whether our window is still in front.
pub fn layout() {
    let a = app();
    let (want, may) = wanted(&a.cfg(), std::env::var_os("MAC_SHELL_CONFIG").is_some());
    if want && !may {
        let _ = std::fs::write(cfg::dir().join("tray-test.txt"), "This copy is a test. It would have taken the icons of all programs. For that it needs \"tray_test = true\" below [bar].\n");
    }
    let bar = a.bar.get();
    let on = want && may && bar.is_some();
    let high = (a.cfg().n("bar.height", 28.0, 20.0, 60.0) * a.scale).round() as i32;
    tray::switch(on, a.main, (a.sw, high), (ICON * a.scale).round() as i32);
    tray::check();
    if let (Some(b), false) = (bar, on) {
        b.extras.clear();
    }
}

#[derive(Default)]
pub struct Extras {
    open: Cell<bool>,
    icons: RefCell<Vec<Icon>>, // as they were drawn
    plan: RefCell<Plan>,
    over: Cell<Option<Spot>>,
    mouse: Cell<isize>,
    down: Cell<Option<(Spot, Button)>>,
    told: Cell<Option<u32>>, // this one knows that the mouse rests on it
    tip: RefCell<Option<Tip>>, // made when it is first needed
    drawn: Cell<Option<Instant>>,
}

impl Extras {
    /// Changes when the bar has to be drawn again.
    pub fn key(&self) -> String {
        if tray::on() { format!("{} {} {:?}", tray::rev(), self.open.get(), self.down.get()) } else { String::new() }
    }

    fn clear(&self) {
        self.icons.borrow_mut().clear();
        *self.plan.borrow_mut() = Plan::default();
        self.open.set(false);
        self.down.set(None);
        self.over.set(None);
        self.told.set(None);
        *self.tip.borrow_mut() = None;
    }

    /// Takes the icons there are now and draws them, up to `x` from the right. Returns where the chevron is.
    pub fn draw(&self, rt: &ID2D1RenderTarget, x: f32, h: f32, white: bool, marked: bool) -> Result<Option<(f32, f32)>> {
        if !tray::on() {
            return Ok(None);
        }
        let (a, c) = (app(), app().cfg());
        let icons = tray::icons();
        let hide = behind(&c);
        let from = a.sw as f32 / 2.0 + if c.b("island.enabled", true) { ISLAND } else { 0.0 } * a.scale;
        let all: Vec<_> = icons.iter().map(|i| (i.n, !hide.contains(&i.name))).collect();
        let p = plan(&all, self.open.get(), from, x, a.scale);
        picture(rt, &p, &icons, Look { h, s: a.scale, white, open: self.open.get(), marked, down: self.down.get().map(|d| d.0) })?;
        let more = p.spots.iter().find(|s| s.2 == Spot::More).map(|s| (s.0, s.1));
        *self.plan.borrow_mut() = p;
        *self.icons.borrow_mut() = icons;
        self.drawn.set(Some(Instant::now()));
        Ok(more)
    }

    fn at(&self, x: i32) -> Option<Spot> {
        self.plan.borrow().spots.iter().find(|s| x as f32 >= s.0 && (x as f32) < s.1).map(|s| s.2)
    }
    fn icon(&self, n: u32) -> Option<Icon> {
        self.icons.borrow().iter().find(|i| i.n == n).cloned()
    }

    /// Tells the program of an icon something, with the place right below the icon.
    fn tell(&self, bar: &Bar, n: u32, act: Act) {
        let x = self.plan.borrow().spots.iter().find(|s| s.2 == Spot::Icon(n)).map_or(0.0, |s| s.0) as i32;
        if let Some(i) = self.icon(n) {
            tray::click(&i, act, (x, bar.bottom()));
        }
    }

    /// Icons changed. Some programs do that many times a second, so the bar is drawn at most ten times.
    pub fn changed(&self, bar: &Bar) {
        if self.drawn.get().is_some_and(|t| t.elapsed() < Duration::from_millis(100)) {
            unsafe { SetTimer(Some(bar.hwnd), SOON, 100, None) };
            return;
        }
        let _ = bar.refresh();
        *self.icons.borrow_mut() = tray::icons(); // also when only a text is new
        if let (true, Some(Spot::Icon(n))) = (self.says(), self.over.get()) {
            match self.icon(n) {
                Some(i) => self.say(bar, Spot::Icon(n), &i.tip),
                None => self.hush(),
            }
        }
    }

    fn say(&self, bar: &Bar, spot: Spot, t: &str) {
        let Some((l, r)) = self.plan.borrow().spots.iter().find(|s| s.2 == spot).map(|s| (s.0, s.1)) else { return };
        let mut tip = self.tip.borrow_mut();
        if tip.is_none() {
            *tip = Tip::new().ok();
        }
        if let Some(p) = tip.as_ref() {
            let _ = p.show(t, ((l + r) / 2.0) as i32, bar.bottom());
        }
    }
    fn says(&self) -> bool {
        self.tip.borrow().as_ref().is_some_and(|t| t.open.get())
    }
    fn hush(&self) {
        if let Some(t) = self.tip.borrow().as_ref() {
            t.hide();
        }
    }

    fn hover(&self, bar: &Bar, spot: Option<Spot>) {
        if self.over.replace(spot) == spot {
            return;
        }
        if let Some(n) = self.told.take() {
            self.tell(bar, n, Act::Leave);
        }
        let shown = self.says();
        self.hush();
        unsafe {
            let _ = KillTimer(Some(bar.hwnd), REST);
            if spot.is_some() {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: bar.hwnd, dwHoverTime: 0 });
                SetTimer(Some(bar.hwnd), REST, if shown { 30 } else { 600 }, None);
            }
        }
    }

    /// The mouse rests on an icon.
    fn rests(&self, bar: &Bar) {
        let Some(spot) = self.over.get().filter(|_| self.down.get().is_none() && !app().bar_busy() && foreign_menu().is_none()) else { return };
        match spot {
            Spot::More => match self.plan.borrow().rest {
                0 => {}
                n if self.open.get() => self.say(bar, spot, &format!("Hide {n}")),
                n => self.say(bar, spot, &format!("Show {n} more")),
            },
            Spot::Icon(n) => match self.icon(n) {
                Some(i) if i.own_popup() => {
                    self.told.set(Some(n));
                    self.tell(bar, n, Act::Rest);
                }
                Some(i) if !i.tip.is_empty() => self.say(bar, spot, &i.tip),
                _ => {}
            },
        }
    }

    /// Menus and small windows close when their program is no longer in front. A click on our bar does not change that by
    /// itself, a click on the Windows taskbar does.
    fn end_popup(&self, bar: &Bar) {
        if let Some(h) = foreign_menu() {
            let _ = unsafe { SendNotifyMessageW(h, WM_CANCELMODE, WPARAM(0), LPARAM(0)) };
        }
        let h = unsafe { GetForegroundWindow() };
        let small = |h| unsafe { !IsWindowVisible(h).as_bool() || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW).0 != 0 };
        if !h.is_invalid() && small(h) && self.icons.borrow().iter().any(|i| i.owns(h)) {
            let _ = unsafe { SetForegroundWindow(bar.hwnd) };
        }
    }

    fn press(&self, bar: &Bar, spot: Spot, b: Button, again: bool) {
        self.hush();
        let _ = unsafe { KillTimer(Some(bar.hwnd), REST) };
        match (spot, b) {
            (Spot::More, Button::Left) if self.plan.borrow().rest > 0 => {
                close_all();
                self.open.set(!self.open.get());
            }
            (Spot::More, Button::Middle) => {}
            (Spot::More, _) => bar.press(Zone::More),
            (Spot::Icon(n), _) => {
                close_all();
                self.down.set(Some((spot, b)));
                self.tell(bar, n, if again { Act::Again(b) } else { Act::Down(b) });
            }
        }
        let _ = bar.refresh();
    }

    /// Messages of the bar's window. True when it was about these icons.
    pub fn heard(&self, bar: &Bar, m: u32, w: WPARAM, l: LPARAM) -> bool {
        if !tray::on() {
            return false;
        }
        let spot = self.at(lo(l));
        let button = |b, again| {
            self.end_popup(bar);
            if let Some(s) = spot {
                self.press(bar, s, b, again);
            }
            spot.is_some()
        };
        match m {
            WM_MOUSEMOVE => {
                self.hover(bar, spot);
                if let (Some(Spot::Icon(n)), true) = (spot, self.mouse.replace(l.0) != l.0) {
                    self.tell(bar, n, Act::Move);
                }
                return false; // the bar may have to do something, too
            }
            WM_MOUSELEAVE => {
                self.down.set(None);
                self.hover(bar, None);
                let _ = bar.refresh();
            }
            WM_TIMER if w.0 == REST => {
                let _ = unsafe { KillTimer(Some(bar.hwnd), REST) };
                self.rests(bar);
            }
            WM_TIMER if w.0 == SOON => {
                let _ = unsafe { KillTimer(Some(bar.hwnd), SOON) };
                self.changed(bar);
            }
            WM_LBUTTONDOWN => return button(Button::Left, false),
            WM_LBUTTONDBLCLK => return button(Button::Left, true),
            WM_RBUTTONDOWN => return button(Button::Right, false),
            WM_RBUTTONDBLCLK => return button(Button::Right, true),
            WM_MBUTTONDOWN => return button(Button::Middle, false),
            WM_MBUTTONDBLCLK => return button(Button::Middle, true),
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let b = match m {
                    WM_LBUTTONUP => Button::Left,
                    WM_RBUTTONUP => Button::Right,
                    _ => Button::Middle,
                };
                let Some((was, _)) = self.down.get().filter(|d| d.1 == b) else { return spot.is_some() };
                self.down.set(None);
                if let (true, Spot::Icon(n)) = (spot == Some(was), was) {
                    self.tell(bar, n, Act::Up(b));
                }
                let _ = bar.refresh();
            }
            _ => return false,
        }
        true
    }

    /// The menu of the chevron: which programs are always in the bar.
    pub fn menu(&self) -> Vec<Item> {
        let hide = behind(&app().cfg());
        let mut v = vec![Item::info("Always in the Menu Bar", "")];
        let mut seen: Vec<String> = vec![];
        for i in self.icons.borrow().iter() {
            if !seen.contains(&i.name) {
                seen.push(i.name.clone());
                let title = app().entry(i.window()).map_or_else(|| i.name.trim_end_matches(".exe").into(), |e| e.name);
                let name = i.name.clone();
                v.push(Item::new(&title, move || turn(&name)).check(!hide.contains(&i.name)));
            }
        }
        v.push(Item::line());
        v.push(Item::new("Menu Bar Settings...", || crate::settings::open(crate::settings::BAR)));
        v
    }

    /// What is shown and where, for the tests. No texts of programs.
    pub fn describe(&self, top: i32, bottom: i32) -> String {
        let (c, hide) = (app().cfg(), behind(&app().cfg()));
        let (want, may) = wanted(&c, std::env::var_os("MAC_SHELL_CONFIG").is_some());
        let p = self.plan.borrow();
        let tip = self.tip.borrow().as_ref().and_then(|t| t.place());
        let mut t = format!("wanted={want} allowed={may} on={} front={} open={} rest={} tip={tip:?}\n", tray::on(), tray::in_front(), self.open.get(), p.rest);
        for i in self.icons.borrow().iter() {
            t += &format!("{} | version={} plain={} always={} text={}\n", i.name, i.version, i.plain, !hide.contains(&i.name), i.tip.chars().count());
        }
        for (l, r, s) in &p.spots {
            let name = match s {
                Spot::More => "chevron".into(),
                Spot::Icon(n) => self.icon(*n).map_or_else(String::new, |i| i.name),
            };
            t += &format!("at {name} | {} {top} {} {bottom}\n", *l as i32, *r as i32);
        }
        t
    }
}

/// Puts the icons of a program behind the chevron, or takes them out, in the user's settings file.
fn turn(name: &str) {
    let v = turned(behind(&app().cfg()), name);
    if cfg::set("bar", "tray_hide", &format!("\"{v}\"")).is_ok() {
        crate::apply_settings();
    }
}

/// The window whose menu is open, when that is another program's.
fn foreign_menu() -> Option<HWND> {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(0, &mut g).ok()?;
        let open = (g.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE)).0 != 0;
        let mut pid = 0;
        GetWindowThreadProcessId(g.hwndMenuOwner, Some(&mut pid));
        (open && pid != 0 && pid != GetCurrentProcessId()).then_some(g.hwndMenuOwner)
    }
}

struct Look {
    h: f32,
    s: f32,
    white: bool,
    open: bool,
    marked: bool, // the menu of the chevron is open
    down: Option<Spot>,
}

fn picture(rt: &ID2D1RenderTarget, p: &Plan, icons: &[Icon], o: Look) -> Result<()> {
    let v = if o.white { 1.0 } else { 0.0 };
    let (s, h) = (o.s, o.h);
    let ink = brush(rt, rgba(v, v, v, 0.96))?;
    let pill = brush(rt, rgba(v, v, v, 0.18))?;
    for &(l, r, spot) in &p.spots {
        let mid = ((l + r) / 2.0, h / 2.0);
        if o.down == Some(spot) || o.marked && spot == Spot::More {
            let w = ((r - l) / 2.0).max(11.0 * s);
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(mid.0 - w, 3.0 * s, mid.0 + w, h - 3.0 * s), radiusX: 6.0 * s, radiusY: 6.0 * s }, &pill) };
        }
        match spot {
            Spot::More => {
                // It points to where the others are, and back when they are there.
                let d = if o.open { -1.8 } else { 1.8 } * s;
                let g = signs::path(rt, (d, -3.6 * s), &[signs::To::Line(-d, 0.0), signs::To::Line(d, 3.6 * s)], false, |x, y| Vector2 { X: mid.0 + x, Y: mid.1 + y })?;
                let ink = if p.rest > 0 { &ink } else { &brush(rt, rgba(v, v, v, 0.5))? };
                unsafe { rt.DrawGeometry(&g, ink, 1.5 * s, &signs::round_ends(rt)?) };
            }
            Spot::Icon(n) => {
                let Some((i, px)) = icons.iter().find(|i| i.n == n).and_then(|i| Some((i, i.picture.as_ref()?))) else { continue };
                let n = (ICON * s).round();
                let (x, y) = ((mid.0 - n / 2.0).round(), (mid.1 - n / 2.0).round());
                let b = if i.plain { bitmap(rt, &inked(px, o.white))? } else { bitmap(rt, px)? };
                unsafe { rt.DrawBitmap(&b, Some(&rect(x, y, x + n, y + n)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
            }
        }
    }
    Ok(())
}

/// The shape of a picture in the colour of the bar's text.
fn inked(p: &Pixels, white: bool) -> Pixels {
    let data = p.data.chunks_exact(4).flat_map(|c| {
        let a = (c[3] as u32 * 245 / 255) as u8;
        if white { [a; 4] } else { [0, 0, 0, a] }
    });
    Pixels { size: p.size, data: data.collect() }
}

fn bitmap(rt: &ID2D1RenderTarget, p: &Pixels) -> Result<ID2D1Bitmap> {
    let f = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
    unsafe { rt.CreateBitmap(D2D_SIZE_U { width: p.size, height: p.size }, Some(p.data.as_ptr() as *const _), p.size * 4, &f) }
}

/// The small window with the text of an icon.
struct Tip {
    hwnd: HWND,
    surf: RefCell<Option<Surface>>,
    text: RefCell<String>,
    open: Cell<bool>,
}

const AROUND: f32 = 10.0; // room for the shadow
const LINES: usize = 5;

struct Quiet;
impl Win for Quiet {
    fn msg(&self, _: HWND, _: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        None
    }
}

impl Tip {
    fn new() -> Result<Self> {
        let hwnd = create(w!("mac-shell tip"), false)?;
        attach(hwnd, Rc::new(Quiet));
        Ok(Self { hwnd, surf: Default::default(), text: Default::default(), open: Default::default() })
    }

    /// Below the bar, its middle at `x`.
    fn show(&self, t: &str, x: i32, y: i32) -> Result<()> {
        if self.open.get() && *self.text.borrow() == t {
            return Ok(());
        }
        if t.is_empty() {
            self.hide();
            return Ok(());
        }
        let a = app();
        let s = a.scale;
        let (w, h) = tip_size(&a.gfx, t, s)?;
        let (w, h) = (w as i32, h as i32);
        let surf = Surface::new(&a.gfx, self.hwnd, w, h)?;
        surf.draw(|rt| tip_picture(&a.gfx, rt, t, (w as f32, h as f32), s, a.light()))?;
        let edge = ((AROUND - 6.0) * s) as i32;
        surf.present((x - w / 2).min(a.sw - w + edge).max(-edge), y - ((AROUND - 5.0) * s) as i32, 255)?;
        *self.surf.borrow_mut() = Some(surf);
        *self.text.borrow_mut() = t.into();
        self.open.set(true);
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        Ok(())
    }

    fn hide(&self) {
        if self.open.replace(false) {
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            *self.surf.borrow_mut() = None;
        }
    }

    fn place(&self) -> Option<(i32, i32, i32, i32)> {
        let mut r = RECT::default();
        (self.open.get() && unsafe { GetWindowRect(self.hwnd, &mut r) }.is_ok()).then_some((r.left, r.top, r.right, r.bottom))
    }
}

impl Drop for Tip {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn tip_size(g: &Gfx, t: &str, s: f32) -> Result<(f32, f32)> {
    let f = g.font(11.5 * s, 450)?;
    let mut w: f32 = 0.0;
    for l in t.lines().take(LINES) {
        w = w.max(text_width(g, &f, l)?);
    }
    let n = t.lines().take(LINES).count() as f32;
    Ok(((w.min(320.0 * s) + (20.0 + 2.0 * AROUND) * s).ceil(), ((n * 15.0 + 8.0 + 2.0 * AROUND) * s).ceil()))
}

fn tip_picture(g: &Gfx, rt: &ID2D1RenderTarget, t: &str, (w, h): (f32, f32), s: f32, light: bool) -> Result<()> {
    let f = g.font_cut(11.5 * s, 450)?;
    let (m, r) = (AROUND * s, 7.0 * s);
    let plate = |by: f32, down: f32| D2D1_ROUNDED_RECT { rect: rect(m - by, m - by + down, w - m + by, h - m + by + down), radiusX: r + by, radiusY: r + by };
    let (paper, ink, line) = if light { (rgba(0.97, 0.97, 0.98, 0.97), rgba(0.0, 0.0, 0.0, 0.85), rgba(0.0, 0.0, 0.0, 0.16)) } else { (rgba(0.17, 0.17, 0.19, 0.97), rgba(1.0, 1.0, 1.0, 0.92), rgba(1.0, 1.0, 1.0, 0.20)) };
    unsafe {
        for i in 1..=6 {
            rt.FillRoundedRectangle(&plate(i as f32 * s, 1.5 * s), &brush(rt, rgba(0.0, 0.0, 0.0, if light { 0.022 } else { 0.05 }))?);
        }
        rt.FillRoundedRectangle(&plate(0.0, 0.0), &brush(rt, paper)?);
        rt.DrawRoundedRectangle(&plate(-0.5, 0.0), &brush(rt, line)?, 1.0, None);
    }
    let ink = brush(rt, ink)?;
    for (i, l) in t.lines().take(LINES).enumerate() {
        let y = m + (4.0 + 15.0 * i as f32) * s;
        text(rt, &f, l, rect(m + 10.0 * s, y, w - m - 9.0 * s, y + 15.0 * s), &ink, Align::Left);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signs::{Sign, draw_battery, sign};

    fn all(n: u32, hidden: &[u32]) -> Vec<(u32, bool)> {
        (1..=n).map(|i| (i, !hidden.contains(&i))).collect()
    }
    fn order(p: &Plan) -> Vec<u32> {
        p.spots.iter().map(|s| if let Spot::Icon(n) = s.2 { n } else { 0 }).collect() // 0 is the chevron
    }

    #[test]
    fn the_chevron_and_the_first_icons_keep_their_places() {
        assert_eq!(plan(&[], false, 500.0, 1000.0, 1.0), Plan::default());
        let few = plan(&all(3, &[]), false, 500.0, 1000.0, 1.0);
        assert_eq!((order(&few), few.rest), (vec![0, 1, 2, 3], 0));
        assert_eq!(few.spots.last().map(|s| (s.0, s.1)), Some((974.0, 1000.0)));
        let shut = plan(&all(12, &[]), false, 500.0, 1000.0, 1.0);
        assert_eq!((order(&shut), shut.rest), (vec![0, 1, 2, 3, 4, 5], 7));
        let open = plan(&all(12, &[]), true, 500.0, 1000.0, 1.0);
        assert_eq!(order(&open), [12, 11, 10, 9, 8, 7, 6, 0, 1, 2, 3, 4, 5]);
        assert_eq!(open.spots[7..], shut.spots[..]); // nothing moves
        assert!(open.spots.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 0.01) && open.spots[0].0 >= 500.0);
        // icons the user does not always want come last, also when there are only a few
        let p = plan(&all(3, &[1, 3]), false, 500.0, 1000.0, 1.0);
        assert_eq!((order(&p), p.rest), (vec![0, 2], 2));
        assert_eq!(order(&plan(&all(3, &[1, 3]), true, 500.0, 1000.0, 1.0)), [3, 1, 0, 2]);
        assert_eq!(order(&plan(&all(7, &[2]), true, 500.0, 1000.0, 1.0)), [2, 7, 0, 1, 3, 4, 5, 6]);
        assert_eq!(order(&plan(&all(2, &[1, 2]), false, 500.0, 1000.0, 1.0)), [0]); // so they can come back
    }

    #[test]
    fn never_wider_than_the_room() {
        for n in [1, 3, 12, 64] {
            for room in 0..700 {
                for s in [1.0, 1.25, 2.0] {
                    for open in [false, true] {
                        let p = plan(&all(n, &[1]), open, 100.0, 100.0 + room as f32, s);
                        assert!(p.spots.first().is_none_or(|f| f.0 >= 99.9), "{n} {room} {s} {open}");
                        assert!(p.spots.iter().all(|i| i.1 - i.0 >= MORE * s - 0.1));
                    }
                }
            }
        }
        // twelve icons fit on a laptop screen of 1920 points at 125 percent, next to the island and all our symbols
        assert_eq!(order(&plan(&all(12, &[]), true, 768.0 + ISLAND, 1536.0 - 360.0, 1.0)).len(), 13);
    }

    #[test]
    fn programs_go_behind_the_chevron_and_come_back() {
        let c = Cfg::parse("[bar]\ntray_hide = \" Steam.exe / My; Chat, 2.exe /\"");
        assert_eq!(behind(&c), ["steam.exe", "my; chat, 2.exe"]);
        assert_eq!(turned(behind(&c), "vpn.exe"), "steam.exe / my; chat, 2.exe / vpn.exe");
        assert_eq!(turned(behind(&c), "steam.exe"), "my; chat, 2.exe");
        assert_eq!(turned(vec!["a.exe".into()], "a.exe"), "");
        assert!(behind(&Cfg::parse("[bar]\ntray_hide = \"\"")).is_empty());
    }

    #[test]
    fn off_unless_it_is_asked_for() {
        assert_eq!(wanted(&Cfg::parse(cfg::DEFAULT), false), (false, true));
        let on = Cfg::parse("[bar]\ntray = true");
        assert_eq!(wanted(&on, false), (true, true));
        assert_eq!(wanted(&on, true), (true, false)); // a test does not touch the rest of the PC
        assert_eq!(wanted(&Cfg::parse("[bar]\ntray = true\ntray_test = true"), true), (true, true));
        assert_eq!(wanted(&Cfg::parse(cfg::DEFAULT), true), (false, false));
    }

    fn pixels(s: &Sprite) -> Pixels {
        let (n, w) = (s.width() as usize, s.width() as usize + 2);
        let data = (0..n * n).flat_map(|i| s.pixels()[(i / n + 1) * w + i % n + 1].to_le_bytes()).collect();
        Pixels { size: n as u32, data }
    }

    /// Icons as programs have them: coloured ones of several sizes, white ones and black ones.
    fn made_up(g: &Gfx) -> Vec<Icon> {
        let f = |rt: &ID2D1RenderTarget, i: u32, n: f32| -> Result<()> {
            let c = [(0.35, 0.39, 0.95), (1.0, 1.0, 1.0), (0.10, 0.23, 0.36), (0.12, 0.72, 0.38), (0.0, 0.0, 0.0), (0.98, 0.55, 0.10), (0.90, 0.20, 0.25), (0.15, 0.68, 0.90), (1.0, 1.0, 1.0), (0.62, 0.30, 0.85), (0.95, 0.77, 0.10), (0.30, 0.32, 0.36)][i as usize % 12];
            let (ink, white) = (brush(rt, rgba(c.0, c.1, c.2, 1.0))?, brush(rt, rgba(1.0, 1.0, 1.0, 1.0))?);
            let all = rect(0.0, 0.0, n, n);
            unsafe {
                match i {
                    1 => sign(rt, Sign::Lock, all, n, &ink)?,
                    4 => sign(rt, Sign::Bluetooth, all, n, &ink)?,
                    8 => sign(rt, Sign::Gear, all, n, &ink)?,
                    _ if i % 3 == 0 => {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(0.0, n * 0.06, n, n * 0.94), radiusX: n * 0.25, radiusY: n * 0.25 }, &ink);
                        sign(rt, [Sign::Note, Sign::Bolt, Sign::Dock, Sign::Play][i as usize / 3], all, n * 0.62, &white)?;
                    }
                    _ => {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: n / 2.0, Y: n / 2.0 }, radiusX: n / 2.0, radiusY: n / 2.0 }, &ink);
                        sign(rt, [Sign::Search, Sign::Plus, Sign::Halves][i as usize % 3], all, n * 0.62, &white)?;
                    }
                }
            }
            Ok(())
        };
        let one = |i: u32| {
            let n = [16, 20, 32, 24][i as usize % 4];
            tray::sample(i + 1, &format!("program {i}.exe"), "Text", pixels(&g.sprite(n, n, |rt| f(rt, i, n as f32)).unwrap()))
        };
        (0..12).map(one).collect()
    }

    /// With MAC_SHELL_TRAY set, a picture of the right half of the bar is written there (PPM), with 0, 3 and 12 icons, the
    /// chevron closed and open, on a dark and on a light wallpaper, and the texts below them.
    #[test]
    fn every_state_can_be_drawn() {
        let g = Gfx::new().unwrap();
        g.use_font("Inter");
        let icons = made_up(&g);
        assert_eq!(icons.iter().map(|i| i.plain).collect::<Vec<_>>(), [false, true, false, false, true, false, false, false, true, false, false, false]);
        let s = 1.25;
        let (w, h, high, half) = (1920.0f32, 28.0 * s, 110.0, 900.0);
        let pic = g
            .sprite((w - half) as i32, high as i32 * 12, |rt| unsafe {
                for (col, white) in [true, false].into_iter().enumerate() {
                    for (row, (n, open, down, marked)) in [(0, false, None, false), (3, false, Some(Spot::Icon(2)), false), (12, false, None, false), (12, true, None, false), (12, false, None, true), (3, false, None, false)].into_iter().enumerate() {
                        let y = (col * 6 + row) as f32 * high;
                        let at = |x: f32, y: f32| rt.SetTransform(&windows_numerics::Matrix3x2::translation(x, y));
                        at(-half, y);
                        let ground = if white { [rgba(0.16, 0.22, 0.42, 1.0), rgba(0.42, 0.24, 0.46, 1.0)] } else { [rgba(0.72, 0.84, 0.95, 1.0), rgba(0.96, 0.86, 0.80, 1.0)] };
                        let stop = |p, color| D2D1_GRADIENT_STOP { position: p, color };
                        rt.FillRectangle(&rect(0.0, 0.0, w, high), &gradient(rt, &[stop(0.0, ground[0]), stop(1.0, ground[1])], (half, 0.0), (w, 0.0))?);
                        rt.FillRectangle(&rect(0.0, 0.0, w, h), &brush(rt, rgba(0.0, 0.0, 0.0, if white { 0.10 } else { 0.012 }))?);
                        // the island with a song, and our own symbols, as bar.rs draws them
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(w / 2.0 - 92.0 * s, 3.0 * s, w / 2.0 + 92.0 * s, 25.0 * s), radiusX: 11.0 * s, radiusY: 11.0 * s }, &brush(rt, rgba(0.0, 0.0, 0.0, 1.0))?);
                        let v = if white { 1.0 } else { 0.0 };
                        let ink = brush(rt, rgba(v, v, v, 0.96))?;
                        let f = g.font(13.0 * s, 500)?;
                        let mut x = w - 8.0 * s;
                        let clock = "Sat Dec 26  9:41 PM";
                        x -= text_width(&g, &f, clock)? + 16.0 * s;
                        text(rt, &f, clock, rect(x + 8.0 * s, 0.0, w, h), &ink, Align::Left);
                        for z in [Sign::Control, Sign::Search, Sign::Wifi, Sign::Sound(2)] {
                            sign(rt, z, rect(x - 32.0 * s, 0.0, x, h), 15.0 * s, &ink)?;
                            x -= 32.0 * s;
                        }
                        let tw = text_width(&g, &f, "85%")? + 6.0 * s;
                        x -= tw + 42.0 * s;
                        text(rt, &f, "85%", rect(x + 8.0 * s, 0.0, x + 60.0 * s, h), &ink, Align::Left);
                        draw_battery(rt, x + 8.0 * s + tw, h / 2.0, s, crate::sys::Battery { present: true, pct: 85, plugged: false, charging: false, left: 0 }, &ink, white)?;
                        let list: Vec<_> = icons[..n].iter().map(|i| (i.n, true)).collect();
                        let p = plan(&list, open, w / 2.0 + ISLAND * s, x, s);
                        assert_eq!(p.spots.len(), if n == 12 && !open { MANY + 1 } else if n > 0 { n + 1 } else { 0 });
                        picture(rt, &p, &icons, Look { h, s, white, open, marked, down })?;
                        let tip = match (n, open) {
                            (12, false) if !marked => "Show 7 more",
                            (12, true) => "Hide 7",
                            (3, _) if down.is_none() => "Some Chat\n3 new messages from people whose names are much too long for one line of a small window",
                            _ => continue,
                        };
                        let (tw, th) = tip_size(&g, tip, s)?;
                        let spot = p.spots.iter().find(|s| (s.2 == Spot::More) == (n == 12)).unwrap();
                        at((spot.0 + spot.1) / 2.0 - tw / 2.0 - half, y + h - 5.0 * s);
                        tip_picture(&g, rt, tip, (tw, th), s, !white)?;
                    }
                }
                Ok(())
            })
            .unwrap();
        if let Some(p) = std::env::var_os("MAC_SHELL_TRAY") {
            let mut out = format!("P6 {} {} 255\n", pic.width() as i32 + 2, pic.height() as i32 + 2).into_bytes();
            out.extend(pic.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(p, out).unwrap();
        }
    }
}
