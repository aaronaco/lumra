//! Where a picture or the pages of a PDF lie in the Preview window, and which parts of them it needs. Only numbers: preview.rs
//! draws them and reader.rs reads the files.
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

/// How a picture is shown: first mirrored, then turned to the right by quarters.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pose {
    pub flip: bool,
    pub turns: u8,
}

impl Pose {
    /// What a camera wrote down about how it was held (EXIF).
    pub fn of(exif: u16) -> Self {
        let (flip, turns) = [(false, 0), (true, 0), (false, 2), (true, 2), (true, 3), (false, 1), (true, 1), (false, 3)].get(exif.wrapping_sub(1) as usize).copied().unwrap_or_default();
        Self { flip, turns }
    }

    pub fn turned(self, by: u8) -> Self {
        Self { turns: (self.turns + by) % 4, ..self }
    }

    pub fn size<T>(self, (w, h): (T, T)) -> (T, T) {
        if self.turns % 2 == 1 { (h, w) } else { (w, h) }
    }

    /// From a spot in the file to the same spot in what is shown. Both go from 0 to 1.
    pub fn there(self, u: f64, v: f64) -> (f64, f64) {
        let u = if self.flip { 1.0 - u } else { u };
        match self.turns {
            0 => (u, v),
            1 => (1.0 - v, u),
            2 => (1.0 - u, 1.0 - v),
            _ => (v, 1.0 - u),
        }
    }

    pub fn back(self, u: f64, v: f64) -> (f64, f64) {
        let (u, v) = match self.turns {
            0 => (u, v),
            1 => (v, 1.0 - u),
            2 => (1.0 - u, 1.0 - v),
            _ => (1.0 - v, u),
        };
        (if self.flip { 1.0 - u } else { u }, v)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Something to read: all of a sheet would be `size` pixels large, and `part` of that is wanted (left, top, width, height).
/// Both as the file has them, not turned.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish {
    pub sheet: usize,
    pub size: (u32, u32),
    pub part: [u32; 4],
    pub small: bool, // for the list at the side
}

impl Wish {
    pub fn all(sheet: usize, size: (u32, u32), small: bool) -> Self {
        Self { sheet, size, part: [0, 0, size.0, size.1], small }
    }
    pub fn whole(&self) -> bool {
        self.part == [0, 0, self.size.0, self.size.1]
    }
    fn holds(&self, p: [u32; 4]) -> bool {
        let q = self.part;
        p[0] >= q[0] && p[1] >= q[1] && p[0] + p[2] <= q[0] + q[2] && p[1] + p[3] <= q[1] + q[3]
    }
}

/// So many pixels of one sheet are kept at once, 4 bytes each. What would need more is only read where one looks.
const MOST: (f64, f64) = (16e6, 8e6); // of a picture, of a page
/// A sheet that is only read in part also has a rough picture of all of it, for while one moves.
const ROUGH: f64 = 1.5e6;
const LARGEST: (f64, f64) = (32.0, 8.0);
const PAD: f64 = 16.0;
const GAP: f64 = 12.0;

/// All sheets below each other and the part of them that the window shows. A picture is one sheet. Sizes are in pixels of
/// the screen.
#[derive(Clone, Default)]
pub struct Sheets {
    sizes: Vec<(f64, f64)>, // at real size, as the file has them
    pub pdf: bool,
    pub pose: Pose,
    scale: f64,
    room: (f64, f64),
    pub zoom: f64,
    pub fit: bool, // the zoom follows the window
    at: (f64, f64), // the spot at the top left of the window
    tops: Vec<f64>, // where each sheet starts, and at the end how high all of them are
    wide: f64,
}

impl Sheets {
    pub fn new(sizes: Vec<(f64, f64)>, pdf: bool, pose: Pose, scale: f64) -> Self {
        Self { sizes, pdf, pose, scale: if pdf { scale } else { 1.0 }, zoom: 1.0, fit: true, ..Default::default() }
    }

    pub fn len(&self) -> usize {
        self.sizes.len()
    }

    /// A size in the file.
    pub fn natural(&self, i: usize) -> (f64, f64) {
        self.sizes.get(i).copied().unwrap_or_default()
    }

    fn pad(&self) -> f64 {
        if self.pdf { PAD * self.scale } else { 0.0 }
    }

    /// How large a sheet is on the screen now, in whole pixels.
    fn size(&self, i: usize) -> (f64, f64) {
        let (w, h) = self.pose.size(self.sizes[i]);
        ((w * self.zoom).round().max(1.0), (h * self.zoom).round().max(1.0))
    }

    /// Finds the zoom if it follows the window, and all places.
    fn lay(&mut self) {
        if self.fit {
            self.zoom = self.fitting();
        }
        let (pad, gap) = (self.pad(), (GAP * self.scale).round());
        let mut y = pad.round();
        self.tops = Vec::with_capacity(self.len() + 1);
        self.wide = 0.0;
        for i in 0..self.len() {
            let (w, h) = self.size(i);
            self.wide = self.wide.max(w + 2.0 * pad);
            self.tops.push(y);
            y += h + if i + 1 < self.len() { gap } else { 0.0 };
        }
        self.tops.push(y + pad.round());
        self.go(0.0, 0.0);
    }

    /// All of a picture, and no larger than it is. Pages are as wide as the window, up to twice their size.
    fn fitting(&self) -> f64 {
        let largest = self.sizes.iter().map(|s| self.pose.size(*s)).fold((1.0, 1.0), |a: (f64, f64), b| (a.0.max(b.0), a.1.max(b.1)));
        let across = (self.room.0 - 2.0 * self.pad()).max(1.0) / largest.0;
        if self.pdf { across.min(2.0) } else { across.min(self.room.1.max(1.0) / largest.1).min(1.0) }
    }

    fn limits(&self) -> (f64, f64) {
        (self.fitting().min(0.1), if self.pdf { LARGEST.1 } else { LARGEST.0 })
    }

    fn high(&self) -> f64 {
        self.tops.last().copied().unwrap_or_default()
    }

    /// How far one can go from the top left.
    fn end(&self) -> (f64, f64) {
        ((self.wide - self.room.0).max(0.0), (self.high() - self.room.1).max(0.0))
    }

    /// Whether there is more to see than fits, across and down.
    pub fn moves(&self) -> (bool, bool) {
        let e = self.end();
        (e.0 > 0.0, e.1 > 0.0)
    }

    pub fn go(&mut self, dx: f64, dy: f64) -> bool {
        let (e, was) = (self.end(), self.at);
        self.at = ((self.at.0 + dx).clamp(0.0, e.0).round(), (self.at.1 + dy).clamp(0.0, e.1).round());
        self.at != was
    }

    /// Which part of the height is seen, from 0 to 1.
    pub fn bar(&self) -> (f64, f64) {
        let h = self.high().max(1.0);
        (self.at.1 / h, ((self.at.1 + self.room.1) / h).min(1.0))
    }

    /// The same across.
    pub fn bar_across(&self) -> (f64, f64) {
        let w = self.wide.max(1.0);
        (self.at.0 / w, ((self.at.0 + self.room.0) / w).min(1.0))
    }

    /// Goes to a part of the height, from 0 to 1.
    pub fn go_to(&mut self, part: f64) -> bool {
        let to = self.high() * part;
        self.go(0.0, to - self.at.1)
    }

    /// Where a sheet lies in the window.
    pub fn place(&self, i: usize) -> Area {
        let (w, h) = self.size(i);
        let x = ((self.wide.max(self.room.0) - w) / 2.0).floor() - self.at.0;
        // What is lower than the window lies in the middle of it.
        let y = self.tops[i] - self.at.1 + ((self.room.1 - self.high()) / 2.0).max(0.0).floor();
        Area { x, y, w, h }
    }

    /// The sheets that can be seen.
    pub fn seen(&self) -> Range<usize> {
        if self.len() == 0 {
            return 0..0;
        }
        let first = self.tops[..self.len()].partition_point(|t| *t <= self.at.1).saturating_sub(1);
        let last = self.tops[..self.len()].partition_point(|t| *t < self.at.1 + self.room.1).max(first + 1);
        // The gap below a sheet is not the sheet.
        let first = if first + 1 < last && self.place(first).y + self.place(first).h <= 0.0 { first + 1 } else { first };
        first..last
    }

    /// The sheet that lies a third below the top, the one that is being read. At the very end it is the last one.
    pub fn page(&self) -> usize {
        let e = self.end().1;
        if e > 0.0 && self.at.1 >= e {
            return self.seen().end.saturating_sub(1);
        }
        self.seen().rev().find(|i| self.place(*i).y <= self.room.1 / 3.0).unwrap_or(self.seen().start)
    }

    /// Brings the top of a sheet to the top of the window.
    pub fn show(&mut self, i: usize) -> bool {
        let Some(top) = self.tops.get(i.min(self.len().saturating_sub(1))).copied() else { return false };
        self.go(0.0, top - (GAP * self.scale).round() - self.at.1)
    }

    /// Changes something and moves the sheets so that the same spot is at this place of the window as before.
    fn hold(&mut self, x: f64, y: f64, change: impl FnOnce(&mut Self)) {
        if self.tops.is_empty() {
            change(self);
            return self.lay();
        }
        let away = |a: &Area| (a.y - y).max(y - a.y - a.h).max(0.0);
        let i = self.seen().min_by(|a, b| away(&self.place(*a)).total_cmp(&away(&self.place(*b)))).unwrap_or(0);
        let a = self.place(i);
        let (u, v) = ((x - a.x) / a.w, (y - a.y) / a.h);
        change(self);
        self.lay();
        let b = self.place(i);
        self.go(b.x + u * b.w - x, b.y + v * b.h - y);
    }

    /// The window has another size.
    pub fn room(&mut self, w: f64, h: f64) {
        if self.room != (w, h) {
            let x = self.room.0 / 2.0;
            self.hold(x, 0.0, |me| me.room = (w, h));
        }
    }

    pub fn zoom_to(&mut self, zoom: f64, x: f64, y: f64) {
        let (least, most) = self.limits();
        self.hold(x, y, |me| (me.zoom, me.fit) = (zoom.clamp(least, most), false));
    }

    /// One step nearer or further away, and never past the real size or the one that fits without stopping there.
    pub fn step(&mut self, nearer: bool, x: f64, y: f64) {
        const K: f64 = 1.25;
        let to = if nearer { self.zoom * K } else { self.zoom / K };
        let (lo, hi) = (self.zoom.min(to), self.zoom.max(to));
        let stop = [1.0, self.fitting()].into_iter().filter(|z| *z > lo * 1.01 && *z < hi * 0.99);
        let stop = if nearer { stop.min_by(f64::total_cmp) } else { stop.max_by(f64::total_cmp) };
        self.zoom_to(stop.unwrap_or(to), x, y);
    }

    pub fn fit(&mut self) {
        let x = self.room.0 / 2.0;
        self.hold(x, 0.0, |me| me.fit = true);
    }

    /// Turns everything to the right by so many quarters.
    pub fn turn(&mut self, by: u8) {
        let page = self.page();
        self.pose = self.pose.turned(by);
        self.lay();
        if self.pdf {
            self.show(page);
        }
    }

    /// What has to be read so that everything in the window is sharp, the most important first. `have` is there already.
    pub fn wishes(&self, have: &[Wish]) -> Vec<Wish> {
        let mut v = vec![];
        let seen = self.seen();
        // The pages before and after come last, so that they are there when one gets to them.
        let near = (self.pdf && !seen.is_empty()).then(|| [seen.end, seen.start.wrapping_sub(1)].into_iter().filter(|i| *i < self.len())).into_iter().flatten();
        for i in seen.clone().chain(near) {
            let (w, h) = self.natural(i);
            let k = if self.pdf { self.zoom } else { self.zoom.min(1.0) }; // a picture has no more than its pixels
            let at = |k: f64| (((w * k).round() as u32).max(1), ((h * k).round() as u32).max(1));
            let (size, most) = (at(k), if self.pdf { MOST.1 } else { MOST.0 });
            let have = |f: &dyn Fn(&Wish) -> bool| have.iter().any(|h| h.sheet == i && !h.small && f(h));
            if size.0 as f64 * size.1 as f64 <= most {
                if !have(&|h| h.whole() && h.size == size) {
                    v.push(Wish::all(i, size, false));
                }
                continue;
            }
            if !have(&|h| h.whole()) {
                v.push(Wish::all(i, at((ROUGH / (w * h)).sqrt().min(1.0)), false));
            }
            if let Some((need, more)) = self.part(i, size).filter(|_| seen.contains(&i))
                && !have(&|h| h.size == size && h.holds(need))
            {
                v.push(Wish { sheet: i, size, part: more, small: false });
            }
        }
        v
    }

    /// The part of a sheet that is seen, in a file where the whole one has this size, and the same with some room around.
    fn part(&self, i: usize, size: (u32, u32)) -> Option<([u32; 4], [u32; 4])> {
        let a = self.place(i);
        let (l, r) = ((-a.x / a.w).max(0.0), ((self.room.0 - a.x) / a.w).min(1.0));
        let (t, b) = ((-a.y / a.h).max(0.0), ((self.room.1 - a.y) / a.h).min(1.0));
        if l >= r || t >= b {
            return None;
        }
        let (p, q) = (self.pose.back(l, t), self.pose.back(r, b));
        let cut = |more: f64| {
            let one = |a: f64, b: f64, n: u32| {
                let (a, b) = (a.min(b), a.max(b));
                let m = (b - a) * more;
                let from = (((a - m) * n as f64 + 0.001).floor().max(0.0) as u32).min(n - 1);
                (from, (((b + m) * n as f64 - 0.001).ceil() as u32).clamp(from + 1, n) - from)
            };
            let (x, y) = (one(p.0, q.0, size.0), one(p.1, q.1, size.1));
            [x.0, y.0, x.1, y.1]
        };
        Some((cut(0.0), cut(0.3)))
    }

    /// Whether this is worth keeping for what is seen now.
    pub fn near(&self, i: usize) -> bool {
        let r = self.seen();
        i + 1 >= r.start && i <= r.end
    }

    pub fn matrix(&self, w: &Wish) -> [f64; 6] {
        matrix(self.pose, self.place(w.sheet), w)
    }
}

/// Turns the pixels of something that was read into places on `a`, where the whole sheet lies: x and y of a pixel are
/// multiplied by the first four numbers, and the last two are added.
pub fn matrix(pose: Pose, a: Area, w: &Wish) -> [f64; 6] {
    let spot = |x: f64, y: f64| {
        let (u, v) = pose.there((w.part[0] as f64 + x) / w.size.0 as f64, (w.part[1] as f64 + y) / w.size.1 as f64);
        (a.x + u * a.w, a.y + v * a.h)
    };
    let (o, x, y) = (spot(0.0, 0.0), spot(1.0, 0.0), spot(0.0, 1.0));
    [x.0 - o.0, x.1 - o.1, y.0 - o.0, y.1 - o.1, o.0, o.1]
}

/// The file before or after this one, by name as Explorer sorts them.
pub fn beside(all: &[PathBuf], now: &Path, by: isize) -> Option<PathBuf> {
    let i = all.iter().position(|p| p.file_name().zip(now.file_name()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b)))?;
    all.get(i.checked_add_signed(by)?).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn picture(w: f64, h: f64, room: (f64, f64)) -> Sheets {
        let mut s = Sheets::new(vec![(w, h)], false, Pose::default(), 1.25);
        s.room(room.0, room.1);
        s
    }

    fn pages(n: usize) -> Sheets {
        let mut s = Sheets::new(vec![(800.0, 1100.0); n], true, Pose::default(), 1.0);
        s.room(832.0, 700.0);
        s
    }

    /// The spot of a sheet that lies here, from 0 to 1.
    fn under(s: &Sheets, i: usize, x: f64, y: f64) -> (f64, f64) {
        let a = s.place(i);
        ((x - a.x) / a.w, (y - a.y) / a.h)
    }

    #[test]
    fn a_picture_fits_and_is_never_made_larger() {
        assert_eq!(picture(4000.0, 3000.0, (1000.0, 600.0)).zoom, 0.2);
        let s = picture(64.0, 64.0, (1000.0, 600.0));
        assert_eq!((s.zoom, s.place(0)), (1.0, Area { x: 468.0, y: 268.0, w: 64.0, h: 64.0 }), "small ones lie in the middle");
        assert_eq!(s.moves(), (false, false));
        let mut s = picture(4000.0, 1000.0, (1000.0, 600.0));
        s.turn(1);
        assert_eq!((s.zoom, s.place(0).w, s.place(0).h), (0.15, 150.0, 600.0), "it fits again when it is turned");
    }

    #[test]
    fn the_spot_under_the_mouse_stays() {
        let mut s = picture(4000.0, 3000.0, (1000.0, 700.0));
        s.zoom_to(1.0, 500.0, 350.0);
        for (x, y, z) in [(200.0, 100.0, 1.4), (800.0, 650.0, 2.6), (430.0, 300.0, 5.0), (430.0, 300.0, 1.7), (500.0, 350.0, 1.0)] {
            let was = under(&s, 0, x, y);
            s.zoom_to(z, x, y);
            let now = under(&s, 0, x, y);
            let a = s.place(0);
            assert!((was.0 - now.0).abs() * a.w <= 1.0 && (was.1 - now.1).abs() * a.h <= 1.0, "{was:?} {now:?} at {z}");
            assert!(!s.fit);
        }
        let mut s = pages(9);
        s.go(0.0, 2700.0);
        let i = s.seen().find(|i| s.place(*i).y <= 300.0 && s.place(*i).y + s.place(*i).h > 300.0).unwrap();
        let was = under(&s, i, 400.0, 300.0);
        s.zoom_to(2.2, 400.0, 300.0);
        let now = under(&s, i, 400.0, 300.0);
        assert!((was.0 - now.0).abs() * 1760.0 <= 1.0 && (was.1 - now.1).abs() * 2420.0 <= 1.0, "also in the middle of a PDF");
    }

    #[test]
    fn steps_stop_at_the_real_size_and_at_the_one_that_fits() {
        let mut s = picture(2000.0, 1000.0, (1000.0, 700.0));
        let mut seen = vec![s.zoom];
        for _ in 0..30 {
            s.step(true, 500.0, 350.0);
            seen.push(s.zoom);
        }
        assert!(seen.windows(2).all(|w| w[1] > w[0] || w[1] == LARGEST.0) && seen.contains(&1.0) && *seen.last().unwrap() == LARGEST.0, "{seen:?}");
        let mut seen = vec![];
        for _ in 0..60 {
            s.step(false, 500.0, 350.0);
            seen.push(s.zoom);
        }
        assert!(seen.contains(&1.0) && seen.contains(&0.5) && *seen.last().unwrap() == 0.1, "{seen:?}");
        s.fit();
        assert_eq!((s.zoom, s.fit), (0.5, true));
        s.room(500.0, 700.0);
        assert_eq!(s.zoom, 0.25, "it follows the window");
    }

    #[test]
    fn nothing_can_be_moved_out_of_the_window() {
        let mut s = picture(1000.0, 1000.0, (400.0, 300.0));
        s.zoom_to(1.0, 0.0, 0.0);
        s.go(-50.0, -50.0);
        assert_eq!((s.place(0).x, s.place(0).y), (0.0, 0.0));
        assert!(s.go(9999.0, 9999.0) && !s.go(1.0, 1.0));
        assert_eq!((s.place(0).x, s.place(0).y), (-600.0, -700.0));
        assert_eq!((s.bar(), s.bar_across()), ((0.7, 1.0), (0.6, 1.0)));
    }

    #[test]
    fn pages_lie_below_each_other() {
        let s = pages(4);
        assert_eq!(s.zoom, 1.0, "as wide as the window");
        assert_eq!(s.place(0), Area { x: 16.0, y: 16.0, w: 800.0, h: 1100.0 });
        assert_eq!(s.place(1).y, 16.0 + 1100.0 + 12.0);
        assert_eq!(s.high(), 2.0 * 16.0 + 4.0 * 1100.0 + 3.0 * 12.0);
        let mut mixed = Sheets::new(vec![(800.0, 1000.0), (400.0, 300.0)], true, Pose::default(), 1.0);
        mixed.room(832.0, 700.0);
        assert_eq!(mixed.place(1).x, 216.0, "a small one lies in the middle");
        let mut one = Sheets::new(vec![(100.0, 100.0)], true, Pose::default(), 1.0);
        one.room(1000.0, 700.0);
        assert_eq!((one.zoom, one.place(0)), (2.0, Area { x: 400.0, y: 250.0, w: 200.0, h: 200.0 }));
        let mut none = Sheets::new(vec![], true, Pose::default(), 1.0);
        none.room(800.0, 700.0);
        assert!(none.seen().is_empty() && none.wishes(&[]).is_empty() && !none.show(3));
    }

    #[test]
    fn only_the_pages_in_view_are_needed() {
        let mut s = pages(100);
        let need = |s: &Sheets, have: &[Wish]| s.wishes(have).iter().map(|w| w.sheet).collect::<Vec<_>>();
        assert_eq!((s.seen(), s.page(), need(&s, &[])), (0..1, 0, vec![0, 1]), "and the next one, last");
        s.go(0.0, 600.0);
        assert_eq!((s.seen(), s.page(), need(&s, &[])), (0..2, 0, vec![0, 1, 2]));
        s.go(0.0, 450.0);
        assert_eq!(s.page(), 1);
        assert!(s.show(50));
        assert_eq!((s.seen(), s.page(), s.place(50).y), (50..51, 50, 12.0));
        let w = s.wishes(&[]);
        assert_eq!((w.iter().map(|w| w.sheet).collect::<Vec<_>>(), w[0].size, w[0].whole()), (vec![50, 51, 49], (800, 1100), true));
        assert_eq!(need(&s, &w[..2]), [49], "what is there is not read again");
        assert!(s.near(49) && s.near(51) && !s.near(48) && !s.near(52));
        s.go(0.0, 1e9);
        assert_eq!((s.page(), s.seen().end), (99, 100));
        s.go_to(0.5);
        assert!(s.page().abs_diff(50) < 2);
        // exactly at the gap between two pages
        s.show(10);
        s.go(0.0, 1100.0 + 12.0 + 3.0);
        assert_eq!(s.seen(), 11..12);
    }

    #[test]
    fn large_pictures_are_only_read_where_one_looks() {
        let mut s = picture(10000.0, 5000.0, (1000.0, 700.0));
        assert_eq!(s.wishes(&[]), [Wish::all(0, (1000, 500), false)], "all of it, as small as it is shown");
        let small = Wish::all(0, (1000, 500), false);
        s.zoom_to(1.0, 500.0, 350.0);
        let w = s.wishes(&[small]);
        assert_eq!((w.len(), w[0].size), (1, (10000, 5000)));
        let p = w[0].part;
        assert_eq!((p[2], p[3]), (1600, 1120), "what is seen and some room around it");
        assert!(s.wishes(&[small, w[0]]).is_empty());
        s.go(200.0, 100.0);
        assert!(s.wishes(&[small, w[0]]).is_empty(), "a short way needs nothing new");
        s.go(400.0, 0.0);
        assert_eq!(s.wishes(&[small, w[0]]).len(), 1);
        s.zoom_to(3.0, 500.0, 350.0);
        assert!(s.wishes(&[small]).iter().all(|w| w.size == (10000, 5000)), "there are no more pixels than these");
        assert_eq!(s.wishes(&[]).len(), 2, "first a rough one of everything");
        // turned to the right, the top left corner shows what is at the bottom left in the file
        s.turn(1);
        s.go(-1e9, -1e9);
        let p = s.wishes(&[small])[0].part;
        assert!(p[0] == 0 && p[1] + p[3] == 5000, "{p:?}");
        // one of 12 megapixels is read once
        let mut s = picture(4000.0, 3000.0, (1000.0, 700.0));
        s.zoom_to(2.0, 0.0, 0.0);
        assert_eq!(s.wishes(&[]), [Wish::all(0, (4000, 3000), false)]);
    }

    #[test]
    fn cameras_say_how_they_were_held() {
        // Where the top left corner of the file has to be seen, and the top right one.
        let want = [(1, (0, 0), (1, 0)), (2, (1, 0), (0, 0)), (3, (1, 1), (0, 1)), (4, (0, 1), (1, 1)), (5, (0, 0), (0, 1)), (6, (1, 0), (1, 1)), (7, (1, 1), (1, 0)), (8, (0, 1), (0, 0)), (0, (0, 0), (1, 0)), (99, (0, 0), (1, 0))];
        for (n, a, b) in want {
            let p = Pose::of(n);
            let to = |u, v| { let q = p.there(u, v); (q.0 as i32, q.1 as i32) };
            assert_eq!((to(0.0, 0.0), to(1.0, 0.0)), (a, b), "{n}");
            let q = p.there(0.2, 0.7);
            let r = p.back(q.0, q.1);
            assert!((r.0 - 0.2).abs() < EPS && (r.1 - 0.7).abs() < EPS, "{n} and back");
        }
        assert_eq!(Pose::of(6).size((400, 300)), (300, 400));
        assert_eq!(Pose::of(8).turned(1), Pose::default());
    }

    #[test]
    fn pixels_get_to_their_places() {
        let mut s = picture(400.0, 200.0, (400.0, 400.0));
        let all = Wish::all(0, (400, 200), false);
        assert_eq!(s.matrix(&all), [1.0, 0.0, 0.0, 1.0, 0.0, 100.0], "one to one");
        s.turn(1);
        let m = s.matrix(&all);
        let at = |x: f64, y: f64| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        assert!(near(at(0.0, 0.0), (300.0, 0.0)) && near(at(400.0, 0.0), (300.0, 400.0)) && near(at(0.0, 200.0), (100.0, 0.0)));
        let part = Wish { sheet: 0, size: (800, 400), part: [400, 0, 200, 200], small: false };
        let m = s.matrix(&part);
        assert!(near((m[4], m[5]), (300.0, 200.0)) && near((m[0], m[1]), (0.0, 0.5)), "{m:?}");
    }

    #[test]
    fn next_and_previous_in_a_folder() {
        let all: Vec<PathBuf> = ["a1.png", "a2.png", "a10.png"].map(|n| Path::new(r"C:\x").join(n)).into();
        let go = |n: &str, by| beside(&all, &Path::new(r"C:\x").join(n), by).map(|p| p.file_name().unwrap().to_string_lossy().to_string());
        assert_eq!((go("a1.png", 1), go("A2.PNG", 1), go("a2.png", -1)), (Some("a2.png".into()), Some("a10.png".into()), Some("a1.png".into())));
        assert_eq!((go("a1.png", -1), go("a10.png", 1), go("gone.png", 1)), (None, None, None));
    }
}
