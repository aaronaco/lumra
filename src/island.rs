//! The Dynamic Island: a small black pill in the middle of the menu bar that grows to show what is happening,
//! such as the song that is playing, the volume while it changes, or the charger. Everything is drawn here, by us.
use crate::{
    app::app,
    apps, bar,
    gfx::*,
    media::{self, COVER, Press, Song},
    pace::Pace,
    signs::{Sign, sign},
    sys,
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
        Media::Audio::{AUDIO_VOLUME_NOTIFICATION_DATA, Endpoints::*},
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

const STEP: u32 = WM_APP + 20;
const BEAT: usize = 1; // the bars that move with the music
const END: usize = 2; // look again: something was only shown for a moment
const LEAVE: usize = 3; // the mouse went away
const ASK: usize = 4; // several messages about one new song come at once

/// The largest size, with a little room for the bounce.
const W: f32 = 390.0;
const H: f32 = 164.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Show {
    /// Nothing at all, for those who do not want to see the empty pill.
    Gone,
    Idle,
    Music,
    /// A new song, with its name.
    Track,
    Volume,
    Power,
    /// The player, after a click.
    Player,
}
use Show::*;

/// A value on a spring.
#[derive(Clone, Copy, Default)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    fn step(&mut self, to: f32, ms: f32) {
        let mut t = ms / 1000.0;
        while t > 0.0 {
            let dt = t.min(0.004);
            self.v += (430.0 * (to - self.x) - 31.0 * self.v) * dt;
            self.x += self.v * dt;
            t -= dt;
        }
    }
    fn rests(&self, to: f32) -> bool {
        (self.x - to).abs() < 0.15 && self.v.abs() < 3.0
    }
}

/// Windows calls this from a thread of its own whenever the volume changes.
#[implement(IAudioEndpointVolumeCallback)]
struct Ear(isize);

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        unsafe { PostMessageW(Some(HWND(self.0 as *mut _)), crate::SOUND, WPARAM(0), LPARAM(0)) }
    }
}

struct Heard {
    device: String,
    volume: IAudioEndpointVolume,
    ear: IAudioEndpointVolumeCallback,
}

impl Drop for Heard {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.ear) };
    }
}

pub struct Island {
    pub hwnd: HWND,
    surf: RefCell<Option<Surface>>,
    pace: Pace,
    last: Cell<Instant>,
    size: Cell<(Spring, Spring)>,
    level: Cell<Spring>, // the volume bar
    now: Cell<Show>,
    was: Cell<Show>,
    since: Cell<Instant>,
    brief: Cell<Option<(Show, Instant)>>, // until then
    open: Cell<bool>,
    hover: Cell<bool>,
    real: Cell<bool>, // the real mouse did this, not a test
    covered: Cell<bool>,
    song: RefCell<Option<Song>>,
    named: RefCell<(String, String)>, // the last song whose name was shown
    read: Cell<Instant>,
    stopped: Cell<Instant>, // when the music was paused
    tint: Cell<[f32; 3]>,
    volume: Cell<Option<(u32, bool)>>,
    battery: Cell<sys::Battery>,
    heard: RefCell<Option<Heard>>,
    down: Cell<Option<Press>>,
    beats: Cell<u32>,
    started: Instant,
}

/// Makes the island, or puts it away, as the settings say.
pub fn layout() {
    let (a, c) = (app(), app().cfg());
    let on = c.b("island.enabled", true) && a.bar.get().is_some();
    if on && a.island.get().is_none() {
        if let Ok(i) = Island::new() {
            let _ = a.island.set(i);
        }
    }
    if let Some(i) = a.island.get() {
        i.arrange(on);
    }
}

fn after(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The colour of a cover that stands out most, made bright enough for black. White for one without colour.
fn strongest(px: &[u8]) -> [f32; 3] {
    let (mut sum, mut all) = ([0.0f32; 3], 0.0f32);
    for p in px.chunks_exact(4).step_by(7) {
        let c = [p[2], p[1], p[0]].map(|v| v as f32 / 255.0);
        let (hi, lo) = (c.iter().fold(0.0f32, |a, b| a.max(*b)), c.iter().fold(1.0f32, |a, b| a.min(*b)));
        let w = (hi - lo).powi(2) * hi;
        all += w;
        for i in 0..3 {
            sum[i] += c[i] * w;
        }
    }
    let n = px.len() as f32 / 28.0;
    if n < 1.0 || all / n < 0.004 {
        return [0.92; 3];
    }
    let c = sum.map(|v| v / all);
    let hi = c.iter().fold(0.0f32, |a, b| a.max(*b)).max(0.01);
    c.map(|v| 0.18 + 0.82 * v / hi)
}

/// How high the bars stand at a moment, 0 to 1. Each has a rhythm of its own.
fn bars(t: f32) -> [f32; 4] {
    [(7.3, 0.0), (9.7, 1.3), (8.1, 2.9), (11.3, 4.1)].map(|(f, p)| {
        let v = (t * f + p).sin() * 0.6 + (t * f * 0.37 + p * 2.0).sin() * 0.4;
        0.22 + 0.78 * (v * 0.5 + 0.5)
    })
}

impl Island {
    fn new() -> Result<Rc<Self>> {
        let hwnd = create(w!("mac-shell island"), false)?;
        let now = Instant::now();
        let o = Rc::new(Self {
            hwnd,
            surf: Default::default(),
            pace: Pace::new(hwnd, STEP),
            last: Cell::new(now),
            size: Default::default(),
            level: Default::default(),
            now: Cell::new(Gone),
            was: Cell::new(Gone),
            since: Cell::new(now),
            brief: Default::default(),
            open: Default::default(),
            hover: Default::default(),
            real: Default::default(),
            covered: Default::default(),
            song: Default::default(),
            named: Default::default(),
            read: Cell::new(now),
            stopped: Cell::new(now),
            tint: Cell::new([0.92; 3]),
            volume: Cell::new(sys::volume()),
            battery: Cell::new(sys::battery()),
            heard: Default::default(),
            down: Default::default(),
            beats: Default::default(),
            started: now,
        });
        attach(hwnd, o.clone());
        Ok(o)
    }

    fn arrange(&self, on: bool) {
        let a = app();
        if !on {
            self.open.set(false);
            self.brief.set(None);
            *self.song.borrow_mut() = None;
            *self.heard.borrow_mut() = None;
            *self.surf.borrow_mut() = None;
            self.pace.set(false);
            self.now.set(Gone);
            self.size.set(Default::default());
            for t in [BEAT, END, LEAVE, ASK] {
                let _ = unsafe { KillTimer(Some(self.hwnd), t) };
            }
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            return;
        }
        let first = self.surf.borrow().is_none();
        *self.surf.borrow_mut() = Surface::new(&a.gfx, self.hwnd, (W * a.scale) as i32, (H * a.scale) as i32).ok();
        self.listen();
        if first && !self.covered.get() {
            let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        }
        self.look_up(None);
        self.update();
        let _ = self.render();
    }

    fn on(&self) -> bool {
        self.surf.borrow().is_some()
    }

    /// Hears about volume changes of the loudspeaker in use. Looks whether that is still the same one.
    fn listen(&self) {
        let Ok((device, volume)) = sys::speaker() else {
            *self.heard.borrow_mut() = None;
            return;
        };
        if self.heard.borrow().as_ref().is_some_and(|h| h.device == device) {
            return;
        }
        self.volume.set(sys::volume()); // headphones have a volume of their own, that is no change
        let ear: IAudioEndpointVolumeCallback = Ear(app().main.0 as isize).into();
        let ok = unsafe { volume.RegisterControlChangeNotify(&ear) }.is_ok();
        *self.heard.borrow_mut() = ok.then_some(Heard { device, volume, ear });
    }

    fn look_up(&self, press: Option<Press>) {
        let c = app().cfg();
        if self.on() && c.b("island.music", true) {
            media::ask(app().main, c.s("island.player", "").to_lowercase(), press);
        } else if self.song.borrow().is_some() {
            *self.song.borrow_mut() = None;
            self.open.set(false);
        }
    }

    /// Something about the music changed.
    pub fn media_changed(&self) {
        if self.on() {
            unsafe { SetTimer(Some(self.hwnd), ASK, 90, None) };
        }
    }

    /// The answer to `look_up`.
    pub fn song(&self, s: Option<Song>) {
        if !self.on() || !app().cfg().b("island.music", true) {
            return;
        }
        let old = self.song.replace(s);
        self.read.set(Instant::now());
        let song = self.song.borrow();
        let (was, is) = (old.as_ref().is_some_and(|s| s.playing), song.as_ref().is_some_and(|s| s.playing));
        if was && !is {
            self.stopped.set(Instant::now());
        }
        match song.as_ref() {
            Some(s) => {
                if old.as_ref().is_none_or(|o| o.cover != s.cover) {
                    self.tint.set(strongest(&s.cover));
                }
                // Players may give the name first and start a moment later, so only one that plays counts as shown.
                let name = (s.title.clone(), s.artist.clone());
                let new = is && self.named.replace(name.clone()) != name;
                if new && self.started.elapsed() > Duration::from_secs(3) {
                    self.brief.set(Some((Track, after(3200))));
                }
            }
            None => {
                self.open.set(false);
                self.brief.set(self.brief.get().filter(|b| b.0 != Track));
            }
        }
        drop(song);
        self.update();
        self.redraw();
    }

    /// The volume changed, by a key, a wheel or a program. Control Center has a slider for it, so not while that is open.
    pub fn volume_changed(&self) {
        let v = sys::volume();
        if !self.on() || self.volume.replace(v) == v || v.is_none() {
            return;
        }
        let busy = app().control.get().is_some_and(|c| c.open.get());
        if app().cfg().b("island.volume", true) && !busy && !self.open.get() {
            if self.now.get() != Volume {
                self.level.set(Spring { x: self.loudness(), v: 0.0 });
            }
            self.brief.set(Some((Volume, after(1700))));
            self.update();
            self.animate();
        }
    }

    fn loudness(&self) -> f32 {
        self.volume.get().map_or(0.0, |(p, m)| if m { 0.0 } else { p as f32 })
    }

    /// Every two seconds, and when Windows tells about the charger.
    pub fn tick(&self) {
        if !self.on() {
            return;
        }
        self.listen();
        self.power(sys::battery());
        if self.now.get() == Player {
            self.look_up(None); // the place in the song, when someone moved it
        }
    }

    pub fn power(&self, b: sys::Battery) {
        let old = self.battery.replace(b);
        let low = !b.plugged && b.pct <= 20 && old.pct > 20;
        if self.on() && b.present && (b.plugged != old.plugged || low) && app().cfg().b("island.power", true) && !self.open.get() {
            self.brief.set(Some((Power, after(3000))));
            self.update();
        }
        if self.now.get() == Power {
            self.redraw();
        }
    }

    /// A game or video has the whole screen.
    pub fn cover(&self, on: bool) {
        if self.covered.replace(on) != on && self.on() {
            self.open.set(false);
            self.brief.set(None);
            let _ = unsafe { ShowWindow(self.hwnd, if on { SW_HIDE } else { SW_SHOWNOACTIVATE }) };
            self.update();
        }
    }

    fn want(&self) -> Show {
        let song = self.song.borrow();
        if self.open.get() && song.is_some() {
            return Player;
        }
        if let Some((s, _)) = self.brief.get().filter(|b| b.1 > Instant::now()) {
            return s;
        }
        match song.as_ref() {
            // paused: stays a while, to press play again
            Some(s) if s.playing || self.stopped.get().elapsed() < Duration::from_secs(12) && self.started.elapsed() > Duration::from_secs(13) => Music,
            _ if app().cfg().b("island.idle", true) => Idle,
            _ => Gone,
        }
    }

    /// Width and height for something to show.
    fn room(&self, s: Show) -> (f32, f32) {
        match s {
            Gone => (30.0, 0.0),
            Idle => (92.0, 22.0),
            Music => (184.0, 22.0),
            Track => (self.track_width(), 32.0),
            Volume | Power => (252.0, 32.0),
            Player => (364.0, if self.song.borrow().as_ref().is_some_and(|s| s.length > 1.0) { 150.0 } else { 122.0 }),
        }
    }

    fn track_width(&self) -> f32 {
        let (a, song) = (app(), self.song.borrow());
        let Some(s) = song.as_ref() else { return 184.0 };
        let wide = |t: &str, w| a.gfx.font(12.5, w).and_then(|f| text_width(&a.gfx, &f, t)).unwrap_or(120.0);
        (wide(&s.title, 600) + if s.artist.is_empty() { 0.0 } else { wide(&s.artist, 400) + 7.0 } + 84.0).clamp(184.0, 350.0)
    }

    /// Decides what to show now, and wakes up again when that will change.
    fn update(&self) {
        let s = self.want();
        if s != self.now.get() {
            self.was.set(self.now.replace(s));
            self.since.set(Instant::now());
            self.animate();
        }
        let next = self.brief.get().map(|b| b.1).filter(|t| *t > Instant::now());
        let rest = Duration::from_secs(12).saturating_sub(self.stopped.get().elapsed());
        let next = next.map(|t| t - Instant::now()).or((s == Music && !self.playing()).then_some(rest));
        unsafe {
            match next {
                Some(d) => SetTimer(Some(self.hwnd), END, d.as_millis() as u32 + 15, None),
                None => KillTimer(Some(self.hwnd), END).map_or(0, |_| 0),
            };
            if self.playing() && matches!(s, Music | Track | Player) && !self.covered.get() {
                SetTimer(Some(self.hwnd), BEAT, 100, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), BEAT);
            }
        }
    }

    fn playing(&self) -> bool {
        self.song.borrow().as_ref().is_some_and(|s| s.playing)
    }

    fn animate(&self) {
        if !self.covered.get() && !self.pace.set(true) {
            self.last.set(Instant::now());
        }
    }

    fn redraw(&self) {
        if !self.pace.on() && !self.covered.get() {
            let _ = self.render();
        }
    }

    fn goal(&self) -> (f32, f32) {
        let (w, h) = self.room(self.now.get());
        // It swells a little under the mouse, to show that it can be pressed.
        if self.hover.get() && matches!(self.now.get(), Idle | Music) { (w + 10.0, h + 3.0) } else { (w, h) }
    }

    fn step(&self) {
        let now = Instant::now();
        let ms = ((now - self.last.replace(now)).as_secs_f32() * 1000.0).min(40.0);
        let ((mut w, mut h), to) = (self.size.get(), self.goal());
        w.step(to.0, ms);
        h.step(to.1, ms);
        let mut l = self.level.get();
        l.step(self.loudness(), ms);
        self.level.set(l);
        if w.rests(to.0) && h.rests(to.1) && l.rests(self.loudness()) && self.since.get().elapsed().as_millis() > 320 {
            (w, h) = (Spring { x: to.0, v: 0.0 }, Spring { x: to.1, v: 0.0 });
            self.level.set(Spring { x: self.loudness(), v: 0.0 });
            self.pace.set(false);
        }
        self.size.set((w, h));
        let _ = self.render();
    }

    /// The pill, in pixels of the window.
    fn body(&self) -> D2D_RECT_F {
        let (s, (w, h)) = (app().scale, self.size.get());
        let top = self.top();
        let (cx, w, h) = (W * s / 2.0, w.x.clamp(0.0, W) * s, h.x.clamp(0.0, H - 4.0) * s);
        rect(cx - w / 2.0, top, cx + w / 2.0, top + h)
    }

    /// The small pill is in the middle of the bar. Everything else grows down from there.
    fn top(&self) -> f32 {
        let s = app().scale;
        ((app().cfg().n("bar.height", 28.0, 20.0, 60.0) * s - 22.0 * s) / 2.0).max(2.0).round()
    }

    fn render(&self) -> Result<()> {
        let (a, surf) = (app(), self.surf.borrow());
        let Some(surf) = surf.as_ref() else { return Ok(()) };
        let (s, b) = (a.scale, self.body());
        let (h, age) = (b.bottom - b.top, self.since.get().elapsed().as_secs_f32());
        surf.draw(|rt| unsafe {
            if h < 1.0 {
                return Ok(());
            }
            let r = (h / 2.0).min(36.0 * s);
            let pill = D2D1_ROUNDED_RECT { rect: b, radiusX: r, radiusY: r };
            rt.FillRoundedRectangle(&pill, &brush(rt, rgba(0.0, 0.0, 0.0, 1.0))?);
            // The old goes quickly, then the new comes, a little smaller at first.
            for (show, alpha) in [(self.was.get(), 1.0 - age / 0.10), (self.now.get(), ((age - 0.07) / 0.20).min(1.0))] {
                if alpha <= 0.0 || matches!(show, Idle | Gone) {
                    continue;
                }
                let (w, h) = self.room(show);
                let k = if show == self.now.get() { 0.90 + 0.10 * (1.0 - (1.0 - alpha).powi(3)) } else { 1.0 };
                let mid = Vector2 { X: W * s / 2.0, Y: b.top };
                // While the pill is a little higher than its content, that stays in the middle.
                let more = if h < 40.0 { ((b.bottom - b.top) - h * s) / 2.0 } else { 0.0 };
                rt.SetTransform(&(Matrix3x2::translation(-mid.X, -mid.Y) * Matrix3x2::scale(k * s, k * s) * Matrix3x2::translation(mid.X, mid.Y + more)));
                let clip = |v: D2D_RECT_F| rect((v.left - mid.X) / (k * s) + mid.X, (v.top - mid.Y - more) / (k * s) + mid.Y, (v.right - mid.X) / (k * s) + mid.X, (v.bottom - mid.Y - more) / (k * s) + mid.Y);
                let layer = alpha < 1.0; // only while it fades: a layer costs much more than a clip
                if layer {
                    rt.PushLayer(&D2D1_LAYER_PARAMETERS { contentBounds: clip(b), maskTransform: Matrix3x2::identity(), opacity: alpha, ..Default::default() }, None);
                } else {
                    rt.PushAxisAlignedClip(&clip(b), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                }
                let r = self.content(rt, show, mid.X - w / 2.0, mid.Y, w, h);
                if layer { rt.PopLayer() } else { rt.PopAxisAlignedClip() }
                rt.SetTransform(&Matrix3x2::identity());
                r?;
            }
            // A hair of light, so it also has an edge on black.
            let e = D2D1_ROUNDED_RECT { rect: rect(b.left + 0.5, b.top + 0.5, b.right - 0.5, b.bottom - 0.5), radiusX: r - 0.5, radiusY: r - 0.5 };
            rt.DrawRoundedRectangle(&e, &brush(rt, rgba(1.0, 1.0, 1.0, 0.10))?, 1.0, None);
            Ok(())
        })?;
        let y = a.bar.get().map_or(0, |b| b.top());
        surf.present((a.sw - surf.w) / 2, y, 255)
    }

    /// Draws one state. All sizes are those of a screen at 100%, `x` and `y` are its corner.
    fn content(&self, rt: &ID2D1RenderTarget, show: Show, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        let g = &app().gfx;
        let white = brush(rt, rgba(1.0, 1.0, 1.0, 1.0))?;
        let grey = brush(rt, rgba(1.0, 1.0, 1.0, 0.58))?;
        let dark = brush(rt, rgba(0.23, 0.23, 0.24, 1.0))?; // solid: the parts of a symbol lie on top of each other
        let mid = y + h / 2.0;
        let bar = |l: f32, t: f32, r: f32, b: f32, c: &ID2D1SolidColorBrush| unsafe {
            let n = ((b - t) / 2.0).min((r - l) / 2.0);
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(l, t, r, b), radiusX: n, radiusY: n }, c)
        };
        let song = self.song.borrow();
        let song = song.as_ref();
        match show {
            Gone | Idle => {}
            Music => {
                self.cover_at(rt, song, x + 4.0, mid - 7.5, 15.0, 4.0)?;
                self.sound(rt, show, x, y, w, h)?;
            }
            Track => {
                self.cover_at(rt, song, x + 6.0, mid - 10.0, 20.0, 5.0)?;
                self.sound(rt, show, x, y, w, h)?;
                if let Some(s) = song {
                    let (bold, thin) = (g.font_cut(12.5, 600)?, g.font_cut(12.5, 400)?);
                    let (l, r) = (x + 34.0, x + w - 40.0);
                    let n = text_width(g, &bold, &s.title)?.ceil() + 1.0;
                    text(rt, &bold, &s.title, rect(l, y, (l + n).min(r), y + h), &white, Align::Left);
                    if l + n + 7.0 < r - 10.0 {
                        text(rt, &thin, &s.artist, rect(l + n + 6.0, y, r, y + h), &grey, Align::Left);
                    }
                }
            }
            Volume => {
                let (p, mute) = self.volume.get().unwrap_or_default();
                let waves = if mute || p == 0 { 0 } else if p < 34 { 1 } else if p < 67 { 2 } else { 3 };
                sign(rt, Sign::Sound(waves), rect(x + 12.0, y, x + 32.0, y + h), 16.0, &white)?;
                let (l, r) = (x + 42.0, x + w - 48.0);
                bar(l, mid - 2.5, r, mid + 2.5, &dark);
                let to = l + (r - l) * (self.level.get().x / 100.0).clamp(0.0, 1.0);
                if to > l + 1.0 {
                    bar(l, mid - 2.5, to.max(l + 5.0), mid + 2.5, &white);
                }
                text(rt, &g.font(12.0, 600)?, &if mute { "Off".into() } else { format!("{p}%") }, rect(r, y, x + w - 14.0, y + h), &white, Align::Right);
            }
            Power => {
                let b = self.battery.get();
                let (label, c) = match b {
                    _ if b.plugged && b.pct >= 99 => ("Charged", [0.20, 0.84, 0.35]),
                    _ if b.charging => ("Charging", [0.20, 0.84, 0.35]),
                    _ if b.plugged => ("Plugged In", [0.20, 0.84, 0.35]),
                    _ if b.pct <= 20 => ("Low Battery", [1.0, 0.27, 0.23]),
                    _ => ("On Battery", [1.0, 1.0, 1.0]),
                };
                let c = brush(rt, rgba(c[0], c[1], c[2], 1.0))?;
                text(rt, &g.font(12.5, 500)?, label, rect(x + 16.0, y, x + 140.0, y + h), &white, Align::Left);
                text(rt, &g.font(12.5, 600)?, &format!("{}%", b.pct), rect(x + 120.0, y, x + w - 48.0, y + h), &c, Align::Right);
                bar::draw_battery(rt, x + w - 42.0, mid, 1.0, b, &c, true)?;
            }
            Player => {
                let Some(s) = song else { return Ok(()) };
                self.cover_at(rt, song, x + 18.0, y + 18.0, 52.0, 11.0)?;
                text(rt, &g.font_cut(14.5, 600)?, &s.title, rect(x + 82.0, y + 23.0, x + w - 54.0, y + 43.0), &white, Align::Left);
                text(rt, &g.font_cut(13.0, 400)?, &s.artist, rect(x + 82.0, y + 43.0, x + w - 54.0, y + 62.0), &grey, Align::Left);
                self.sound(rt, show, x, y, w, h)?;
                if s.length > 1.0 {
                    let (at, cy, f) = (self.place(s), y + 89.0, g.font(11.0, 500)?);
                    text(rt, &f, &clock(at), rect(x + 18.0, cy - 9.0, x + 62.0, cy + 9.0), &grey, Align::Left);
                    text(rt, &f, &format!("-{}", clock(s.length - at)), rect(x + w - 70.0, cy - 9.0, x + w - 18.0, cy + 9.0), &grey, Align::Right);
                    let (l, r) = (x + 62.0, x + w - 62.0);
                    bar(l, cy - 3.0, r, cy + 3.0, &dark);
                    bar(l, cy - 3.0, l + ((r - l) * (at / s.length) as f32).max(6.0), cy + 3.0, &white);
                }
                let cy = y + h - 28.0;
                for (i, (z, n)) in [(Sign::Skip(false), 22.0), (if s.playing { Sign::Pause } else { Sign::Play }, 27.0), (Sign::Skip(true), 22.0)].into_iter().enumerate() {
                    let cx = x + w / 2.0 + (i as f32 - 1.0) * 66.0;
                    let can = [s.back, true, s.next][i];
                    if self.down.get() == Some([Press::Back, Press::Toggle, Press::Next][i]) {
                        unsafe { rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 21.0, radiusY: 21.0 }, &brush(rt, rgba(1.0, 1.0, 1.0, 0.16))?) };
                    }
                    sign(rt, z, rect(cx - 20.0, cy - 20.0, cx + 20.0, cy + 20.0), n, if can { &white } else { &dark })?;
                }
            }
        }
        Ok(())
    }

    /// Where the song is now.
    fn place(&self, s: &Song) -> f64 {
        (s.at + if s.playing { self.read.get().elapsed().as_secs_f64() } else { 0.0 }).min(s.length)
    }

    /// The picture of the album, or a note when there is none.
    fn cover_at(&self, rt: &ID2D1RenderTarget, song: Option<&Song>, x: f32, y: f32, n: f32, r: f32) -> Result<()> {
        let place = rect(x, y, x + n, y + n);
        let shape = D2D1_ROUNDED_RECT { rect: place, radiusX: r, radiusY: r };
        match song.filter(|s| !s.cover.is_empty()) {
            Some(s) => unsafe {
                let p = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
                let b = rt.CreateBitmap(D2D_SIZE_U { width: COVER, height: COVER }, Some(s.cover.as_ptr().cast()), COVER * 4, &p)?;
                let k = n / COVER as f32;
                let b = rt.CreateBitmapBrush(&b, None, None)?;
                b.SetTransform(&(Matrix3x2::scale(k, k) * Matrix3x2::translation(x, y)));
                rt.FillRoundedRectangle(&shape, &b);
            },
            None => {
                unsafe { rt.FillRoundedRectangle(&shape, &brush(rt, rgba(1.0, 1.0, 1.0, 0.18))?) };
                sign(rt, Sign::Note, place, n * 0.62, &brush(rt, rgba(1.0, 1.0, 1.0, 0.85))?)?;
            }
        }
        Ok(())
    }

    /// The left end, the middle and the height of the bars, in a state that has its corner at 0, 0.
    fn bars_at(show: Show, w: f32, h: f32) -> (f32, f32, f32) {
        match show {
            Player => (w - 42.0, 44.0, 20.0),
            Track => (w - 30.0, h / 2.0, 13.0),
            _ => (w - 24.0, h / 2.0, 11.0),
        }
    }

    /// The next beat: only the bars are drawn anew, and once a second the time in the player.
    fn beat(&self) -> Result<()> {
        let (show, n) = (self.now.get(), self.beats.replace(self.beats.get() + 1));
        if self.pace.on() || self.covered.get() || !matches!(show, Music | Track | Player) {
            return Ok(());
        }
        if show == Player && n % 10 == 0 {
            return self.render();
        }
        let (s, b, surf) = (app().scale, self.body(), self.surf.borrow());
        let Some(surf) = surf.as_ref() else { return Ok(()) };
        let (w, h) = self.room(show);
        let (l, mid, high) = Self::bars_at(show, w, h);
        let (x, y) = (W * s / 2.0 - w / 2.0 * s, b.top + if show == Player { 0.0 } else { ((b.bottom - b.top) - h * s) / 2.0 });
        let r = RECT { left: (x + (l - 1.0) * s) as i32, top: (y + (mid - high / 2.0 - 1.0) * s) as i32, right: (x + (l + high * 1.2) * s) as i32, bottom: (y + (mid + high / 2.0 + 2.0) * s) as i32 };
        let r = RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(surf.w), bottom: r.bottom.min(surf.h) };
        let to = surf.canvas();
        to.set(r.left, r.top, r.right, r.bottom, pixel(rgba(0.0, 0.0, 0.0, 1.0)));
        for (l, t, r, b) in self.each_bar(l, mid, high) {
            to.bar(x + l * s, y + t * s, x + r * s, y + b * s, self.tint.get());
        }
        surf.patch(r)
    }

    /// Left, top, right and bottom of the four bars at this moment.
    fn each_bar(&self, x: f32, mid: f32, high: f32) -> [(f32, f32, f32, f32); 4] {
        let all = if self.playing() { bars(self.started.elapsed().as_secs_f32()) } else { [0.0; 4] };
        let n = high * 0.18;
        std::array::from_fn(|i| {
            let (l, t) = (x + i as f32 * n * 1.75, (all[i] * high).max(n) / 2.0);
            (l, mid - t, l + n, mid + t)
        })
    }

    /// Four bars that move while music plays, in the colour of the cover.
    fn sound(&self, rt: &ID2D1RenderTarget, show: Show, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        let (l, mid, high) = Self::bars_at(show, w, h);
        let (x, mid) = (x + l, y + mid);
        let c = self.tint.get();
        let ink = brush(rt, rgba(c[0], c[1], c[2], 1.0))?;
        for (l, t, r, b) in self.each_bar(x, mid, high) {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(l, t, r, b), radiusX: (r - l) / 2.0, radiusY: (r - l) / 2.0 }, &ink) };
        }
        Ok(())
    }

    /// The button at a point of the window, while the player is open.
    fn button(&self, l: LPARAM) -> Option<Press> {
        let (s, b) = (app().scale, self.body());
        let (x, y) = ((lo(l) as f32 - W * s / 2.0) / s, (hi(l) as f32 - b.bottom) / s + 28.0);
        let i = (0..3).find(|i| (x - (*i as f32 - 1.0) * 66.0).hypot(y) < 24.0)?;
        Some([Press::Back, Press::Toggle, Press::Next][i])
    }

    /// Brings the program that plays to the front.
    fn visit(&self) {
        let Some(id) = self.song.borrow().as_ref().map(|s| s.app.to_lowercase()) else { return };
        let stem = |s: &str| s.rsplit(['\\', '/']).next().unwrap_or(s).trim_end_matches(".exe").to_lowercase();
        let of = |h: &HWND| app().entry(*h).is_some_and(|e| e.id.eq_ignore_ascii_case(&id) || stem(&e.target) == stem(&id));
        if let Some(h) = apps::windows().into_iter().find(of) {
            apps::activate(h);
        }
    }

    fn click(&self, l: LPARAM) {
        if self.now.get() != Player {
            if self.song.borrow().is_some() {
                self.open.set(true);
                self.look_up(None);
                self.update();
            } else {
                // Nothing to open: only a small bounce.
                let (mut w, mut h) = self.size.get();
                (w.v, h.v) = (w.v + 190.0, h.v + 55.0);
                self.size.set((w, h));
                self.animate();
            }
            return;
        }
        let (s, b) = (app().scale, self.body());
        if let Some(p) = self.button(l) {
            self.look_up(Some(p));
        } else if (hi(l) as f32 - b.top) / s < 76.0 {
            self.open.set(false);
            self.update();
            self.visit();
        }
    }

    pub fn describe(&self) -> String {
        let (s, b) = (self.song.borrow(), self.body());
        let y = app().bar.get().map_or(0, |b| b.top()) as f32;
        let x = (app().sw - self.surf.borrow().as_ref().map_or(0, |s| s.w)) as f32 / 2.0;
        let mut t = format!("volume={}\non={}\nshow={:?}\nbody={:.0} {:.0} {:.0} {:.0}\nmoving={}\n", self.volume.get().map_or(0, |v| v.0), self.on(), self.now.get(), b.left + x, b.top + y, b.right + x, b.bottom + y, self.pace.on());
        if let Some(s) = s.as_ref() {
            t += &format!("title={}\nartist={}\napp={}\nplaying={}\nat={:.1}\nlength={:.1}\ncover={}\nback={}\nnext={}\n", s.title, s.artist, s.app, s.playing, self.place(s), s.length, !s.cover.is_empty(), s.back, s.next);
        }
        t
    }
}

impl Win for Island {
    fn msg(&self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match m {
            STEP => {
                if self.pace.on() {
                    self.step();
                }
                self.pace.done();
            }
            WM_TIMER => match w.0 {
                BEAT => {
                    let _ = self.beat();
                }
                END => self.update(),
                ASK => {
                    let _ = unsafe { KillTimer(Some(h), ASK) };
                    self.look_up(None);
                }
                _ => {
                    let _ = unsafe { KillTimer(Some(h), LEAVE) };
                    if !self.hover.get() && self.open.replace(false) {
                        self.update();
                    }
                }
            },
            WM_MOUSEMOVE => {
                let mut p = POINT::default();
                let r = self.surf.borrow().as_ref().map_or(0, |s| s.w);
                let real = unsafe { GetCursorPos(&mut p) }.is_ok() && (p.x - (app().sw - r) / 2 - lo(l)).abs() < 24;
                self.real.set(real); // a test sends messages without the real mouse
                if real && !self.hover.replace(true) {
                    let _ = unsafe { TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }) };
                    self.animate();
                }
            }
            WM_MOUSELEAVE => {
                self.hover.set(false);
                self.down.set(None);
                self.animate();
                if self.real.get() {
                    unsafe { SetTimer(Some(h), LEAVE, 550, None) };
                }
            }
            WM_LBUTTONDOWN => {
                self.down.set((self.now.get() == Player).then(|| self.button(l)).flatten());
                self.redraw();
            }
            WM_LBUTTONUP => {
                self.down.set(None);
                self.click(l);
                self.redraw();
            }
            WM_MOUSEWHEEL => sys::change_volume(if (w.0 >> 16) as i16 > 0 { 4 } else { -4 }),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_comes_to_rest_with_little_overshoot() {
        let (mut s, mut top) = (Spring::default(), 0.0f32);
        for _ in 0..60 {
            s.step(100.0, 16.0);
            top = top.max(s.x);
        }
        assert!(s.rests(100.0) && top > 100.0 && top < 106.0, "{top}");
    }

    #[test]
    fn times_are_written_as_players_do() {
        assert_eq!([clock(0.0), clock(65.9), clock(3725.0), clock(-1.0)], ["0:00", "1:05", "1:02:05", "0:00"]);
    }

    #[test]
    fn bars_take_the_colour_of_the_cover() {
        let of = |c: [u8; 4]| strongest(&c.repeat(400));
        let red = of([20, 20, 200, 255]);
        assert!(red[0] > 0.95 && red[1] < 0.35);
        assert_eq!(of([90, 90, 90, 255]), [0.92; 3]);
        assert_eq!(strongest(&[]), [0.92; 3]);
        for t in 0..200 {
            assert!(bars(t as f32 * 0.1).iter().all(|v| (0.2..=1.0).contains(v)));
        }
    }
}
