//! What the widgets show and how they are drawn. All sizes are before scaling.
use super::{
    grid::{Kind, SMALL, Size},
    note::Text,
};
use crate::{
    app::App,
    center::{Sheet, days},
    dates::{self, Month},
    gfx::*,
    signs::{Sign, To, path, round_ends, sign},
    sys::{self, Battery},
};
use windows::{
    Win32::{
        Foundation::SYSTEMTIME,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

const PAD: f32 = 16.0;
const RED: [f32; 3] = [1.0, 0.27, 0.23];
const BLUE: [f32; 3] = [0.04, 0.48, 1.0];
const GREEN: [f32; 3] = [0.20, 0.78, 0.35];
const ORANGE: [f32; 3] = [1.0, 0.58, 0.0];
const YELLOW: [f32; 3] = [1.0, 0.80, 0.16];

/// Everything that a picture depends on. As long as it is the same, nothing is drawn.
#[derive(Clone, PartialEq, Debug)]
pub enum Facts {
    Time { hour: u16, minute: u16, second: Option<u16>, digits: String, day: Day },
    Day(Day),
    Battery(Battery),
    System { cpu: u32, memory: u32, used: String, past: Vec<u8> },
    Note(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Day {
    pub month: Month,
    pub day: i32,
}

pub const PAST: usize = 60; // looks at the processor that the medium one remembers

impl Day {
    pub fn of(t: &SYSTEMTIME) -> Self {
        Self { month: Month { year: t.wYear as i32, month: t.wMonth as i32 }, day: t.wDay as i32 }
    }
    /// In the user's language, for example with "dddd".
    fn name(self, format: &str) -> String {
        dates::name(&SYSTEMTIME { wYear: self.month.year as u16, wMonth: self.month.month as u16, wDay: self.day as u16, ..Default::default() }, format)
    }
    fn next(self, n: i32) -> Self {
        let (mut m, mut d) = (self.month, self.day + n);
        while d > m.days() {
            d -= m.days();
            m = m.add(1);
        }
        while d < 1 {
            m = m.add(-1);
            d += m.days();
        }
        Self { month: m, day: d }
    }
    /// 0 is Monday.
    fn weekday(self) -> i32 {
        (self.month.starts() + self.day - 1) % 7
    }
    /// The seven days of its week.
    pub fn week(self, first: i32) -> [Day; 7] {
        let back = (self.weekday() - first).rem_euclid(7);
        std::array::from_fn(|i| self.next(i as i32 - back))
    }
    /// How many days of the year have begun, and how many it has.
    pub fn of_year(self) -> (i32, i32) {
        let jan = Month { month: 1, ..self.month };
        let before = |n: i32| (0..n).map(|i| jan.add(i).days()).sum::<i32>();
        (before(self.month.month - 1) + self.day, before(12))
    }
}

/// `format` is how the menu bar writes the time.
pub fn time(t: &SYSTEMTIME, seconds: bool, format: &str) -> Facts {
    Facts::Time { hour: t.wHour % 12, minute: t.wMinute, second: seconds.then_some(t.wSecond), digits: sys::time_at(Some(t), format), day: Day::of(t) }
}

/// Places the text of a note, all of it, also what is below the card.
pub fn writing(g: &Gfx, t: &[u16], size: Size, s: f32) -> Result<IDWriteTextLayout> {
    let (b, line) = (body(size), LINE * s);
    unsafe {
        let l = g.dw.CreateTextLayout(t, &g.font(12.5 * s, 400)?, (b.right - b.left) * s, 1.0e6)?;
        l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line * 0.8)?;
        Ok(l)
    }
}
pub const LINE: f32 = 17.0;

/// Where the text of a note is on the card.
pub fn body(size: Size) -> D2D_RECT_F {
    rect(14.0, 40.0, size.width() - 14.0, 40.0 + 6.0 * LINE + 8.0)
}

/// The caret's place in the text, in pixels: its left side and the top of its line.
pub fn caret(l: &IDWriteTextLayout, at: usize, s: f32) -> (f32, f32) {
    let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
    let _ = unsafe { l.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut m) };
    (x, (y / (LINE * s)).round() * LINE * s)
}

/// The place in the text that is nearest to a point in pixels.
pub fn point(l: &IDWriteTextLayout, t: &[u16], x: f32, y: f32) -> usize {
    let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
    if unsafe { l.HitTestPoint(x, y, &mut after, &mut inside, &mut m) }.is_err() {
        return t.len();
    }
    let at = m.textPosition as usize;
    // Behind the last letter of a line is already the next line, so stay in front of the space or the break there.
    let end = t.get(at).is_some_and(|u| *u == 10 || (*u == 32 && !inside.as_bool()));
    if after.as_bool() && !end { (at + m.length as usize).min(t.len()) } else { at }
}

pub fn lines(l: &IDWriteTextLayout) -> f32 {
    let mut m = DWRITE_TEXT_METRICS::default();
    let _ = unsafe { l.GetMetrics(&mut m) };
    m.lineCount as f32
}

/// How far the text of a note has to go up for the caret to be seen, in lines.
pub fn scroll(caret: f32, now: f32, s: f32) -> f32 {
    let (line, rows) = ((caret / (LINE * s)).round(), 6.0);
    now.clamp((line - rows + 1.0).max(0.0), line)
}

/// A note that somebody types in, and how many lines are above the card.
pub struct Typing<'a> {
    pub text: &'a Text,
    pub up: f32,
}

struct Page<'a> {
    g: &'a Gfx,
    rt: &'a ID2D1RenderTarget,
    s: f32,
    light: bool,
}

impl Page<'_> {
    fn ink(&self, a: f32) -> Result<ID2D1SolidColorBrush> {
        brush(self.rt, App::ink_on(self.light, a))
    }
    fn paint(&self, c: [f32; 3]) -> Result<ID2D1SolidColorBrush> {
        brush(self.rt, rgba(c[0], c[1], c[2], 1.0))
    }
    fn big(&self, l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
        rect(l * self.s, t * self.s, r * self.s, b * self.s)
    }
    fn at(&self, x: f32, y: f32) -> Vector2 {
        Vector2 { X: x * self.s, Y: y * self.s }
    }
    fn say(&self, t: &str, r: D2D_RECT_F, size: f32, weight: i32, ink: &ID2D1SolidColorBrush, a: Align) -> Result<()> {
        text(self.rt, &self.g.font_cut(size * self.s, weight)?, t, r, ink, a);
        Ok(())
    }
    fn dot(&self, x: f32, y: f32, r: f32, ink: &ID2D1SolidColorBrush) {
        unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: self.at(x, y), radiusX: r * self.s, radiusY: r * self.s }, ink) }
    }
    fn round(&self, r: D2D_RECT_F, k: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: r, radiusX: k * self.s, radiusY: k * self.s }
    }

    /// A ring that is filled clockwise from the top.
    fn gauge(&self, (x, y): (f32, f32), r: f32, wide: f32, part: f32, c: [f32; 3]) -> Result<()> {
        unsafe {
            self.rt.DrawEllipse(&D2D1_ELLIPSE { point: self.at(x, y), radiusX: r * self.s, radiusY: r * self.s }, &self.ink(0.13)?, wide * self.s, None);
            let n = (part.clamp(0.0, 1.0) * 120.0).round() as i32;
            let on = |i: i32| (i as f32 * 3.0).to_radians().sin_cos();
            let to: Vec<To> = (1..=n).map(on).map(|(a, b)| To::Line(x + r * a, y - r * b)).collect();
            if n > 0 {
                let g = path(self.rt, (x, y - r), &to, false, |x, y| self.at(x, y))?;
                self.rt.DrawGeometry(&g, &self.paint(c)?, wide * self.s, &round_ends(self.rt)?);
            }
        }
        Ok(())
    }

    /// The face of a clock, 68 wide from its middle.
    fn dial(&self, (x, y): (f32, f32), hour: u16, minute: u16, second: Option<u16>) -> Result<()> {
        let r = 67.0;
        let ink = self.ink(1.0)?;
        self.dot(x, y, r, &brush(self.rt, if self.light { rgba(1.0, 1.0, 1.0, 0.72) } else { rgba(0.0, 0.0, 0.0, 0.38) })?);
        let turn = |part: f32| (part * std::f32::consts::TAU).sin_cos();
        for i in 0..60 {
            let ((a, b), five) = (turn(i as f32 / 60.0), i % 5 == 0);
            let (from, wide) = if five { (r - 7.0, 1.5) } else { (r - 6.0, 0.8) };
            unsafe { self.rt.DrawLine(self.at(x + from * a, y - from * b), self.at(x + (r - 3.0) * a, y - (r - 3.0) * b), &self.ink(if five { 0.85 } else { 0.32 })?, wide * self.s, None) };
        }
        for h in 1..=12 {
            let (a, b) = turn(h as f32 / 12.0);
            let (cx, cy) = (x + 49.0 * a, y - 49.0 * b);
            self.say(&h.to_string(), self.big(cx - 12.0, cy - 9.0, cx + 12.0, cy + 9.0), 13.0, 600, &ink, Align::Center)?;
        }
        let ends = round_ends(self.rt)?;
        let hand = |part: f32, from: f32, to: f32, wide: f32, ink: &ID2D1SolidColorBrush| {
            let (a, b) = turn(part);
            unsafe { self.rt.DrawLine(self.at(x + from * a, y - from * b), self.at(x + to * a, y - to * b), ink, wide * self.s, &ends) };
        };
        let m = minute as f32 + second.unwrap_or(0) as f32 / 60.0;
        for (part, long) in [((hour as f32 + m / 60.0) / 12.0, 32.0), (m / 60.0, 52.0)] {
            hand(part, 0.0, 12.0, 1.8, &ink); // thin near the middle
            hand(part, 11.0, long, 4.4, &ink);
        }
        self.dot(x, y, 3.2, &ink);
        if let Some(s) = second {
            let c = self.paint(ORANGE)?;
            hand(s as f32 / 60.0, -10.0, 58.0, 1.2, &c);
            self.dot(x, y, 2.3, &c);
        }
        Ok(())
    }

    /// The month in the square that begins at `x`.
    fn month(&self, x: f32, d: Day, title: bool) -> Result<()> {
        let weeks = d.month.weeks(dates::first_day()) as f32;
        let (top, left, column) = (44.0, x + 13.0, (SMALL - 26.0) / 7.0);
        if title {
            self.say(&d.name("MMMM").to_uppercase(), self.big(left + 4.0, 12.0, x + SMALL - PAD, 27.0), 11.0, 700, &self.paint(RED)?, Align::Left)?;
        }
        let up = if title { 0.0 } else { 9.0 };
        let row = (SMALL - 13.0 + up * 0.2 - (top - up)) / weeks;
        days(self.g, self.rt, self.s, self.light, d.month, Some(d.day), &Sheet { left, column, names: (28.0 - up, 42.0 - up, 9.0), top: top - up, row, font: 10.5, dot: row.min(column) / 2.0 - 0.3, others: false })
    }

    /// The day in large numbers, in the square on the left.
    fn today(&self, d: Day) -> Result<()> {
        let ink = self.ink(1.0)?;
        self.say(&d.name("dddd").to_uppercase(), self.big(PAD, 15.0, SMALL - 10.0, 31.0), 12.0, 700, &self.paint(RED)?, Align::Left)?;
        self.say(&d.day.to_string(), self.big(PAD - 3.0, 32.0, SMALL - 8.0, 106.0), 66.0, 350, &ink, Align::Left)?;
        self.say(&d.name("MMMM"), self.big(PAD, 111.0, SMALL - 10.0, 129.0), 14.0, 600, &ink, Align::Left)?;
        self.say(&d.month.year.to_string(), self.big(PAD, 129.0, SMALL - 10.0, 147.0), 13.0, 400, &self.ink(0.6)?, Align::Left)
    }

    /// The charge as a ring with a small notebook in it.
    fn charge(&self, (x, y): (f32, f32), r: f32, b: &Battery) -> Result<()> {
        let part = if b.present { b.pct as f32 / 100.0 } else { 0.0 };
        self.gauge((x, y), r, r * 0.2, part, if b.pct <= 20 && !b.plugged { RED } else { GREEN })?;
        let (k, ink) = (r / 40.0, self.ink(0.9)?);
        let part = |l: f32, t: f32, r: f32, b: f32| self.big(x + l * k, y + t * k, x + r * k, y + b * k);
        unsafe {
            self.rt.DrawRoundedRectangle(&self.round(part(-13.0, -10.0, 13.0, 7.0), 2.4 * k), &ink, 2.2 * k * self.s, None);
            self.rt.FillRoundedRectangle(&self.round(part(-18.5, 8.6, 18.5, 11.4), 1.4 * k), &ink);
        }
        if b.present && b.plugged {
            sign(self.rt, Sign::Bolt, part(-13.0, -10.0, 13.0, 7.0), 11.0 * k * self.s, &ink)?;
        }
        Ok(())
    }

    fn load(&self, cpu: u32, memory: u32) -> Result<()> {
        let mood = if memory < 75 { GREEN } else if memory < 90 { ORANGE } else { RED };
        for (x, n, name, c) in [(48.0, cpu, "CPU", BLUE), (SMALL - 48.0, memory, "Memory", mood)] {
            self.gauge((x, 62.0), 27.0, 6.5, n as f32 / 100.0, c)?;
            self.say(&format!("{n}%"), self.big(x - 26.0, 52.0, x + 26.0, 72.0), 13.0, 650, &self.ink(1.0)?, Align::Center)?;
            self.say(name, self.big(x - 34.0, 98.0, x + 34.0, 114.0), 12.0, 600, &self.ink(1.0)?, Align::Center)?;
        }
        Ok(())
    }

    /// The processor in the last minutes, the newest look at the right.
    fn graph(&self, r: D2D_RECT_F, past: &[u8]) -> Result<()> {
        let frame = self.round(self.big(r.left, r.top, r.right, r.bottom), 8.0);
        unsafe {
            self.rt.FillRoundedRectangle(&frame, &self.ink(0.06)?);
            for i in 1..4 {
                let y = r.top + (r.bottom - r.top) * i as f32 / 4.0;
                self.rt.FillRectangle(&self.big(r.left, y - 0.3, r.right, y + 0.3), &self.ink(0.08)?);
            }
            if past.len() > 1 {
                let x = |i: usize| r.right - (r.right - r.left) * (past.len() - 1 - i) as f32 / (PAST - 1) as f32;
                let y = |n: u8| r.bottom - 2.0 - (r.bottom - r.top - 5.0) * n.min(100) as f32 / 100.0;
                let line = |from: usize| past.iter().enumerate().skip(from).map(|(i, n)| To::Line(x(i), y(*n)));
                let whole: Vec<To> = line(0).chain([To::Line(r.right, r.bottom)]).collect();
                let map = |x: f32, y: f32| self.at(x, y);
                let clip = self.rt.GetFactory()?.CreateRoundedRectangleGeometry(&frame)?;
                let layer = D2D1_LAYER_PARAMETERS { contentBounds: frame.rect, geometricMask: std::mem::ManuallyDrop::new(Some(clip.cast()?)), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: 1.0, ..Default::default() };
                self.rt.PushLayer(&layer, None);
                let drawn = path(self.rt, (x(0), r.bottom), &whole, true, map).and_then(|area| {
                    self.rt.FillGeometry(&area, &brush(self.rt, rgba(BLUE[0], BLUE[1], BLUE[2], 0.26))?, None);
                    let line: Vec<To> = line(1).collect();
                    self.rt.DrawGeometry(&path(self.rt, (x(0), y(past[0])), &line, false, map)?, &self.paint(BLUE)?, 1.6 * self.s, &round_ends(self.rt)?);
                    Ok(())
                });
                self.rt.PopLayer();
                drop(std::mem::ManuallyDrop::into_inner(layer.geometricMask));
                drawn?;
            }
        }
        Ok(())
    }

    fn note(&self, size: Size, r: f32, t: &str, typing: Option<Typing>) -> Result<()> {
        let (w, b) = (size.width(), body(size));
        let area = self.big(b.left, b.top, b.right, b.top + 6.0 * LINE);
        unsafe {
            self.rt.PushAxisAlignedClip(&self.big(0.0, 0.0, w, 32.0), D2D1_ANTIALIAS_MODE_ALIASED);
            self.rt.FillRoundedRectangle(&self.round(self.big(0.0, 0.0, w, SMALL), r), &self.paint(YELLOW)?);
            self.rt.PopAxisAlignedClip();
            self.say("Notes", self.big(b.left, 0.0, w - 14.0, 32.0), 12.5, 650, &brush(self.rt, rgba(0.0, 0.0, 0.0, 0.78))?, Align::Left)?;
            let ink = self.ink(1.0)?;
            let Some(v) = typing else {
                let (t, ink) = if t.trim().is_empty() { ("Click to write something down.", self.ink(0.5)?) } else { (t, ink) };
                paragraph(self.rt, &self.g.font_cut(12.5 * self.s, 400)?, t, area, LINE * self.s, &ink);
                return Ok(());
            };
            let l = writing(self.g, v.text.units(), size, self.s)?;
            let top = area.top - v.up * LINE * self.s;
            self.rt.PushAxisAlignedClip(&rect(0.0, area.top, w * self.s, area.bottom + 3.0 * self.s), D2D1_ANTIALIAS_MODE_ALIASED);
            let (from, to) = v.text.selected();
            if from != to {
                let mut n = 0; // the first call only counts the lines
                let _ = l.HitTestTextRange(from as u32, (to - from) as u32, area.left, top, None, &mut n);
                let mut some = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize];
                if l.HitTestTextRange(from as u32, (to - from) as u32, area.left, top, Some(&mut some), &mut n).is_ok() {
                    let blue = brush(self.rt, rgba(BLUE[0], BLUE[1], BLUE[2], 0.32))?;
                    for m in &some[..n as usize] {
                        self.rt.FillRectangle(&rect(m.left, m.top, m.left + m.width.max(3.0 * self.s), m.top + m.height), &blue);
                    }
                }
            }
            self.rt.DrawTextLayout(Vector2 { X: area.left, Y: top }, &l, &ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            let (x, y) = caret(&l, v.text.at, self.s);
            let x = (area.left + x).round();
            self.rt.FillRectangle(&rect(x, top + y + 1.0 * self.s, x + (1.6 * self.s).round(), top + y + (LINE - 0.5) * self.s), &self.paint(ORANGE)?);
            self.rt.PopAxisAlignedClip();
        }
        Ok(())
    }
}

/// Minutes in words, for the rest of the battery.
fn left(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min left"),
        (h, 0) => format!("{h} h left"),
        (h, m) => format!("{h} h {m} min left"),
    }
}

fn state(b: &Battery) -> String {
    match b {
        Battery { present: false, .. } => "No battery".into(),
        Battery { plugged: true, pct: 100, .. } => "Fully charged".into(),
        Battery { charging: true, .. } => "Charging".into(),
        Battery { plugged: true, .. } => "Not charging".into(),
        Battery { left: 0, .. } => "On battery".into(),
        b => left(b.left),
    }
}

/// Draws a widget without its glass. `r` is the radius of the card's corners before scaling.
pub fn paint(g: &Gfx, rt: &ID2D1RenderTarget, s: f32, light: bool, size: Size, r: f32, f: &Facts, typing: Option<Typing>, kind: Kind) -> Result<()> {
    let p = Page { g, rt, s, light };
    let (w, wide) = (size.width(), size == Size::Medium);
    let (ink, soft) = (p.ink(1.0)?, p.ink(0.6)?);
    match f {
        Facts::Time { hour, minute, second, digits, day } => {
            p.dial((SMALL / 2.0, SMALL / 2.0), *hour, *minute, *second)?;
            if wide {
                let l = SMALL + 8.0;
                p.say(digits, p.big(l, 45.0, w - 8.0, 87.0), 34.0, 500, &ink, Align::Left)?;
                p.say(&day.name("dddd"), p.big(l + 1.0, 88.0, w - 12.0, 106.0), 14.0, 600, &ink, Align::Left)?;
                p.say(&day.name("d MMMM"), p.big(l + 1.0, 106.0, w - 12.0, 124.0), 13.0, 400, &soft, Align::Left)?;
            }
        }
        Facts::Day(d) if kind == Kind::Calendar => {
            if wide {
                p.today(*d)?;
            }
            p.month(w - SMALL, *d, !wide)?;
        }
        Facts::Day(d) => {
            p.today(*d)?;
            if wide {
                let (l, r) = (SMALL - 6.0, w - 14.0);
                let (first, col) = (dates::first_day(), (r - l) / 7.0);
                p.say("This week", p.big(l + 5.0, 15.0, r, 31.0), 12.0, 600, &ink, Align::Left)?;
                let names = dates::day_names();
                for (i, x) in d.week(first).into_iter().enumerate() {
                    let (a, now) = (l + col * i as f32, x == *d);
                    p.say(&names[(first as usize + i) % 7], p.big(a, 42.0, a + col, 56.0), 9.5, 400, &soft, Align::Center)?;
                    if now {
                        p.dot(a + col / 2.0, 69.5, 11.5, &p.paint(RED)?);
                    }
                    let white = brush(rt, rgba(1.0, 1.0, 1.0, 1.0))?;
                    p.say(&x.day.to_string(), p.big(a, 58.0, a + col, 81.0), 12.5, if now { 650 } else { 400 }, if now { &white } else if x.month == d.month { &ink } else { &soft }, Align::Center)?;
                }
                let (n, all) = d.of_year();
                p.say(&format!("Day {n} of {all}"), p.big(l + 5.0, 109.0, r, 125.0), 12.0, 600, &ink, Align::Left)?;
                let bar = |to: f32| p.round(p.big(l + 5.0, 132.0, l + 5.0 + to, 138.0), 3.0);
                unsafe {
                    rt.FillRoundedRectangle(&bar(r - l - 8.0), &p.ink(0.13)?);
                    rt.FillRoundedRectangle(&bar(((r - l - 8.0) * n as f32 / all as f32).max(6.0)), &p.paint(RED)?);
                }
            }
        }
        Facts::Battery(b) => {
            let number = if b.present { format!("{}%", b.pct) } else { "-".into() };
            if wide {
                p.charge((SMALL / 2.0, SMALL / 2.0), 50.0, b)?;
                let l = SMALL + 8.0;
                p.say("This PC", p.big(l + 1.0, 42.0, w - 12.0, 60.0), 14.0, 600, &ink, Align::Left)?;
                p.say(&number, p.big(l, 60.0, w - 12.0, 102.0), 34.0, 500, &ink, Align::Left)?;
                p.say(&state(b), p.big(l + 1.0, 104.0, w - 12.0, 122.0), 13.0, 400, &soft, Align::Left)?;
            } else {
                p.charge((SMALL / 2.0, 59.0), 38.0, b)?;
                p.say(&number, p.big(0.0, 107.0, w, 131.0), 20.0, 600, &ink, Align::Center)?;
                p.say(&state(b), p.big(4.0, 131.0, w - 4.0, 147.0), 11.5, 400, &soft, Align::Center)?;
            }
        }
        Facts::System { cpu, memory, used, past } => {
            p.load(*cpu, *memory)?;
            p.say(used, p.big(4.0, 126.0, SMALL - 4.0, 142.0), 11.5, 400, &soft, Align::Center)?;
            if wide {
                p.say("Processor", p.big(SMALL + 6.0, 17.0, w - PAD, 33.0), 12.0, 600, &ink, Align::Left)?;
                p.graph(rect(SMALL + 6.0, 40.0, w - PAD, SMALL - PAD - 4.0), past)?;
            }
        }
        Facts::Note(t) => p.note(size, r, t, typing)?,
    }
    Ok(())
}

/// The round button that removes a widget, as large as `r`.
pub fn cross(rt: &ID2D1RenderTarget, r: D2D_RECT_F, light: bool, hot: bool) -> Result<()> {
    let (c, m) = ((r.right - r.left) / 2.0, Vector2 { X: (r.left + r.right) / 2.0, Y: (r.top + r.bottom) / 2.0 });
    let light = light != hot; // the other colour while the mouse is on it
    unsafe {
        let e = |r: f32| D2D1_ELLIPSE { point: m, radiusX: r, radiusY: r };
        rt.FillEllipse(&e(c - 0.5), &brush(rt, if light { rgba(0.93, 0.93, 0.95, 1.0) } else { rgba(0.30, 0.30, 0.33, 1.0) })?);
        rt.DrawEllipse(&e(c - 0.5), &brush(rt, rgba(0.0, 0.0, 0.0, 0.25))?, 1.0, None);
    }
    sign(rt, Sign::Cross, r, c * 0.95, &brush(rt, App::ink_on(light, 0.9))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: year, wMonth: month, wDay: day, wHour: hour, wMinute: minute, wSecond: second, ..Default::default() }
    }

    #[test]
    fn a_new_picture_only_when_something_has_changed() {
        let f = "h:mm tt";
        let clock = |t: &SYSTEMTIME| time(t, false, f);
        assert_eq!(clock(&at(2026, 12, 31, 23, 59, 1)), clock(&at(2026, 12, 31, 23, 59, 59)), "not every second");
        assert_ne!(clock(&at(2026, 12, 31, 23, 59, 59)), clock(&at(2027, 1, 1, 0, 0, 0)));
        assert_ne!(time(&at(2026, 1, 1, 9, 0, 1), true, f), time(&at(2026, 1, 1, 9, 0, 2), true, f), "with a second hand it is every second");
        assert_ne!(clock(&at(2026, 1, 1, 9, 0, 0)), clock(&at(2026, 1, 1, 21, 0, 0)), "morning and evening");
        let day = |t: &SYSTEMTIME| Facts::Day(Day::of(t));
        assert_eq!(day(&at(2026, 12, 31, 0, 0, 0)), day(&at(2026, 12, 31, 23, 59, 59)), "the calendar only at midnight");
        for (a, b) in [((2026, 12, 31), (2027, 1, 1)), ((2026, 2, 28), (2026, 3, 1)), ((2024, 2, 28), (2024, 2, 29)), ((2026, 4, 30), (2026, 5, 1))] {
            let (x, y) = (Day::of(&at(a.0, a.1, a.2, 0, 0, 0)), Day::of(&at(b.0, b.1, b.2, 0, 0, 0)));
            assert_ne!(x, y);
            assert_eq!((x.next(1), y.next(-1)), (y, x));
        }
    }

    #[test]
    fn weeks_and_years_are_right() {
        let day = |y, m, d| Day { month: Month { year: y, month: m }, day: d };
        assert_eq!(day(2026, 12, 26).weekday(), 5, "26 December 2026 is a Saturday");
        for (first, from) in [(0, day(2026, 12, 21)), (6, day(2026, 12, 20)), (5, day(2026, 12, 26))] {
            let w = day(2026, 12, 26).week(first);
            assert_eq!((w[0], w[0].weekday()), (from, first));
        }
        assert_eq!(day(2026, 12, 31).week(0)[6], day(2027, 1, 3), "a week over two years");
        assert_eq!((day(2026, 1, 1).of_year(), day(2026, 12, 31).of_year(), day(2024, 12, 31).of_year(), day(2024, 3, 1).of_year()), ((1, 365), (365, 365), (366, 366), (61, 366)));
    }

    #[test]
    fn the_battery_in_words() {
        let b = Battery { present: true, pct: 60, plugged: false, charging: false, left: 125 };
        let all = [b, Battery { left: 0, ..b }, Battery { left: 45, ..b }, Battery { left: 180, ..b }, Battery { plugged: true, charging: true, ..b }, Battery { plugged: true, ..b }, Battery { plugged: true, pct: 100, ..b }, Battery::default()];
        assert_eq!(all.map(|b| state(&b)), ["2 h 5 min left", "On battery", "45 min left", "3 h left", "Charging", "Not charging", "Fully charged", "No battery"]);
    }

    #[test]
    fn the_caret_follows_the_mouse_and_the_text() {
        let g = Gfx::new().unwrap();
        g.use_font("Inter");
        for s in [1.0, 1.25, 2.0] {
            let t = Text::new("Water the plants on the balcony and in the kitchen\n\nBook the train");
            let l = writing(&g, t.units(), Size::Small, s).unwrap();
            assert!(lines(&l) >= 5.0);
            for i in 0..t.units().len() {
                let (x, y) = caret(&l, i, s);
                let there = point(&l, t.units(), x + 0.1, y + LINE * s / 2.0);
                assert!(there == i || (there + 1 == i && caret(&l, there, s).1 == y) || t.units()[there] == 32, "{i} {there}");
            }
            let end = point(&l, t.units(), 1.0e5, LINE * s / 2.0);
            assert_eq!(caret(&l, end, s).1, 0.0, "the end of a line is on that line");
            assert_eq!(point(&l, t.units(), 1.0e5, 1.0e5), t.units().len());
        }
        assert_eq!([scroll(0.0, 3.0, 1.0), scroll(LINE * 5.0, 0.0, 1.0), scroll(LINE * 6.0, 0.0, 1.0), scroll(LINE * 9.0, 7.0, 1.0)], [0.0, 0.0, 1.0, 7.0]);
    }
}
