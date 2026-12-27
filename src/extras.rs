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
        if let (true, Some(Spot::Icon(n))) = (self.tip.borrow().as_ref().is_some_and(|t| t.open.get()), self.over.get()) {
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
        let shown = self.tip.borrow().as_ref().is_some_and(|t| t.open.get());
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
            end_foreign_menu();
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

/// A menu closes when its program is no longer in front. A click on our bar does not change that, so we have to say it.
fn end_foreign_menu() {
    if let Some(h) = foreign_menu() {
        let _ = unsafe { SendNotifyMessageW(h, WM_CANCELMODE, WPARAM(0), LPARAM(0)) };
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
