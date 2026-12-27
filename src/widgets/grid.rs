//! Which widgets there are and where they lie. The desktop between the menu bar and the dock is a grid of squares, counted
//! from the right and the top: there new ones start, and there they stay when the screen gets another size.
use windows::Win32::Foundation::RECT;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Clock,
    Calendar,
    Date,
    Batteries,
    System,
    Notes,
}
use Kind::*;

pub const KINDS: [Kind; 6] = [Clock, Calendar, Date, Batteries, System, Notes];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Clock => "Clock",
            Calendar => "Calendar",
            Date => "Date",
            Batteries => "Batteries",
            System => "System",
            Notes => "Notes",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    Small,
    Medium,
}
pub const SIZES: [Size; 2] = [Size::Small, Size::Medium];

/// A small widget is a square, a medium one covers two of them with the space between.
pub const SMALL: f32 = 164.0;
pub const GAP: f32 = 16.0;
const STEP: f32 = SMALL + GAP;

impl Size {
    pub fn name(self) -> &'static str {
        if self == Size::Small { "Small" } else { "Medium" }
    }
    fn cells(self) -> i32 {
        if self == Size::Small { 1 } else { 2 }
    }
    /// Before scaling.
    pub fn width(self) -> f32 {
        STEP * self.cells() as f32 - GAP
    }
}

/// The column of its right half and its row.
pub type Square = (i32, i32);

#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub kind: Kind,
    pub size: Size,
    pub at: Option<Square>, // none: wherever there is room
    pub no: u32,          // which note it shows, 0 for all others
}

pub const MOST: usize = 60;

/// Reads the list in the settings, such as "clock small 0 0; notes medium 1 2 1". What makes no sense is left out, and a
/// widget without a proper place gets one later.
pub fn read(text: &str) -> Vec<Card> {
    let mut v: Vec<Card> = vec![];
    for one in text.split(';') {
        let w: Vec<&str> = one.split_whitespace().collect();
        let Some(kind) = w.first().and_then(|w| KINDS.into_iter().find(|k| k.name().eq_ignore_ascii_case(w))) else { continue };
        let size = w.get(1).and_then(|w| SIZES.into_iter().find(|s| s.name().eq_ignore_ascii_case(w))).unwrap_or(Size::Small);
        let n = |i: usize| w.get(i).and_then(|w| w.parse::<i32>().ok()).filter(|n| (0..100).contains(n));
        let no = if kind == Notes { n(4).map(|n| n as u32).filter(|n| *n > 0 && !v.iter().any(|c| c.no == *n)).unwrap_or_else(|| free_note(&v)) } else { 0 };
        v.push(Card { kind, size, at: n(2).zip(n(3)), no });
        if v.len() == MOST {
            break;
        }
    }
    v
}

pub fn write(v: &[Card]) -> String {
    let one = |c: &Card| {
        let mut t = format!("{} {}", c.kind.name(), c.size.name()).to_lowercase();
        match (c.at, c.no) {
            (Some((x, y)), 0) => t += &format!(" {x} {y}"),
            (Some((x, y)), n) => t += &format!(" {x} {y} {n}"),
            (None, 0) => {}
            (None, n) => t += &format!(" - - {n}"),
        }
        t
    };
    v.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// The first note that no widget shows. So one that was removed comes back with its text.
pub fn free_note(v: &[Card]) -> u32 {
    (1..).find(|n| !v.iter().any(|c| c.no == *n)).unwrap_or(1)
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Grid {
    pub cols: i32,
    pub rows: i32,
    right: f32,
    top: f32,
    s: f32,
}

impl Grid {
    /// `area` is the free part of the screen in pixels.
    pub fn new(area: RECT, s: f32) -> Self {
        let n = |len: i32| ((len as f32 / s - GAP) / STEP).floor().max(0.0) as i32;
        Self { cols: n(area.right - area.left), rows: n(area.bottom - area.top), right: area.right as f32, top: area.top as f32, s }
    }

    /// Width and height in pixels.
    pub fn pixels(&self, size: Size) -> (i32, i32) {
        ((size.width() * self.s).round() as i32, (SMALL * self.s).round() as i32)
    }

    /// The upper left corner of a widget, in pixels.
    pub fn corner(&self, (x, y): Square, size: Size) -> (i32, i32) {
        let right = self.right - (GAP + STEP * x as f32) * self.s;
        (right.round() as i32 - self.pixels(size).0, (self.top + (GAP + STEP * y as f32) * self.s).round() as i32)
    }

    fn fits(&self, (x, y): Square, size: Size) -> bool {
        x >= 0 && y >= 0 && x + size.cells() <= self.cols && y < self.rows
    }

    /// The free place that is nearest to this corner in pixels.
    pub fn nearest(&self, taken: &[(Square, Size)], (l, t): (i32, i32), size: Size) -> Option<Square> {
        let far = |c: &Square| {
            let (x, y) = self.corner(*c, size);
            (x - l).pow(2) as i64 + (y - t).pow(2) as i64
        };
        self.free(taken, size).min_by_key(far)
    }

    /// All free places, down the right side first and then column by column to the left.
    pub fn free<'a>(&'a self, taken: &'a [(Square, Size)], size: Size) -> impl Iterator<Item = Square> + 'a {
        (0..self.cols).flat_map(|x| (0..self.rows).map(move |y| (x, y))).filter(move |c| self.fits(*c, size) && !taken.iter().any(|t| meet(*t, (*c, size))))
    }

    /// Where each widget goes. Those whose own place is free keep it, the others get the nearest free one, and what has no
    /// room gets none.
    pub fn arrange(&self, v: &[Card]) -> Vec<Option<Square>> {
        let mut to = vec![None; v.len()];
        let mut taken: Vec<(Square, Size)> = vec![];
        for (c, to) in v.iter().zip(&mut to) {
            *to = c.at.filter(|at| self.fits(*at, c.size) && !taken.iter().any(|t| meet(*t, (*at, c.size))));
            taken.extend(to.map(|at| (at, c.size)));
        }
        for (c, to) in v.iter().zip(&mut to).filter(|(_, to)| to.is_none()) {
            *to = match c.at {
                Some(at) => self.nearest(&taken, self.corner(at, c.size), c.size),
                None => self.free(&taken, c.size).next(),
            };
            taken.extend(to.map(|at| (at, c.size)));
        }
        to
    }
}

/// Whether two widgets would lie on the same square.
fn meet((a, s): (Square, Size), (b, t): (Square, Size)) -> bool {
    a.1 == b.1 && a.0 < b.0 + t.cells() && b.0 < a.0 + s.cells()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(w: i32, h: i32, s: f32) -> Grid {
        Grid::new(RECT { left: 0, top: (28.0 * s) as i32, right: w, bottom: h - (72.0 * s) as i32 }, s)
    }
    fn card(kind: Kind, size: Size, at: Square) -> Card {
        Card { kind, size, at: Some(at), no: 0 }
    }

    #[test]
    fn places_are_kept_in_the_settings() {
        let t = "clock small 0 0; calendar medium 1 0; notes small 0 1 1; notes medium 0 2 3";
        let v = read(t);
        assert_eq!(v.len(), 4);
        assert_eq!(v[1], card(Calendar, Size::Medium, (1, 0)));
        assert_eq!((v[2].no, v[3].no, free_note(&v)), (1, 3, 2));
        assert_eq!(write(&v), t);
        assert_eq!((read("").len(), write(&[])), (0, String::new()));
        let file = format!("[widgets]\ncards = \"{t}\" # mine\n");
        assert_eq!(read(&crate::cfg::Cfg::parse(&file).s("widgets.cards", "")), v);
    }

    #[test]
    fn a_broken_list_does_no_harm() {
        let v = read(" ;;weather small 0 0; CLOCK huge -1 x; notes small 0 0 1; notes small 0 0 1; Date; system medium 9999999999 2;\u{0};calendar medium 99 99");
        let kinds: Vec<Kind> = v.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [Clock, Notes, Notes, Date, System, Calendar]);
        assert_eq!((v[0].size, v[0].at, v[3].at, v[4].at), (Size::Small, None, None, None));
        assert_eq!((v[1].no, v[2].no), (1, 2), "two notes never share a text");
        let g = grid(1920, 1200, 1.25);
        let to = g.arrange(&v);
        assert!(to.iter().all(Option::is_some));
        apart(&g, &v, &to);
        assert_eq!(read(&"clock;".repeat(500)).len(), MOST);
        assert_eq!(read(&write(&v)), v, "also without a place");
    }

    /// No two widgets on one square, and all of them inside the area.
    fn apart(g: &Grid, v: &[Card], to: &[Option<Square>]) {
        let all: Vec<_> = v.iter().zip(to).filter_map(|(c, to)| Some(((*to)?, c.size))).collect();
        for (i, a) in all.iter().enumerate() {
            let ((l, t), (w, h)) = (g.corner(a.0, a.1), g.pixels(a.1));
            assert!(l >= 0 && l + w <= g.right as i32 && t >= g.top as i32, "{a:?}");
            for b in &all[i + 1..] {
                let ((m, u), (x, y)) = (g.corner(b.0, b.1), g.pixels(b.1));
                let gap = (GAP * g.s) as i32 - 1;
                assert!(l + w + gap <= m || m + x + gap <= l || t + h + gap <= u || u + y + gap <= t, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn they_fit_on_every_screen() {
        let v = read("clock small 0 0; calendar medium 1 0; system medium 0 1; notes medium 6 3 1; batteries small 7 0; date small 3 3; clock medium 12 5");
        for (w, h) in [(800, 600), (1280, 720), (1366, 768), (1920, 1080), (1920, 1200), (2560, 1440), (3840, 2160), (1080, 1920), (300, 200)] {
            for s in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
                let g = grid(w, h, s);
                let to = g.arrange(&v);
                apart(&g, &v, &to);
                let bottom = to.iter().flatten().map(|c| g.corner(*c, Size::Small).1 + g.pixels(Size::Small).1).max();
                assert!(bottom.is_none_or(|b| b <= h - (72.0 * s) as i32), "{w}x{h} at {s}");
                let room = g.cols * g.rows;
                assert_eq!(to.iter().flatten().count() == v.len(), room >= 11, "{w}x{h} at {s}: {room} squares"); // 4 medium and 3 small ones
            }
        }
        let g = grid(1920, 1200, 1.25);
        assert_eq!((g.cols, g.rows), (8, 4));
        assert_eq!(g.corner((0, 0), Size::Small), (1920 - 20 - 205, 35 + 20), "the first one is at the top right");
        assert_eq!(g.corner((0, 1), Size::Medium), (1920 - 20 - 430, 35 + 20 + 225));
        assert_eq!(grid(100, 100, 1.0).arrange(&v), [None; 7], "no room at all");
    }

    #[test]
    fn a_smaller_screen_moves_only_what_has_to_move() {
        let v = read("clock small 0 0; date small 7 3; system small 7 2; calendar medium 5 0");
        let (large, small) = (grid(1920, 1200, 1.25), grid(1280, 800, 1.25));
        assert_eq!(large.arrange(&v), v.iter().map(|c| c.at).collect::<Vec<_>>());
        assert_eq!((small.cols, small.rows), (5, 2));
        let to = small.arrange(&v);
        assert_eq!(to[0], Some((0, 0)));
        assert_eq!(to[1], Some((4, 1)), "the nearest corner");
        apart(&small, &v, &to);
    }

    #[test]
    fn new_ones_come_from_the_right_and_a_moved_one_goes_to_the_nearest_free_place() {
        let g = grid(1920, 1200, 1.25);
        let mut taken = vec![((0, 0), Size::Small)];
        assert_eq!(g.free(&taken, Size::Small).next(), Some((0, 1)));
        assert_eq!(g.free(&taken, Size::Medium).next(), Some((0, 1)));
        taken.extend([((0, 1), Size::Medium), ((0, 2), Size::Small), ((0, 3), Size::Small)]);
        assert_eq!(g.free(&taken, Size::Small).next(), Some((1, 0)));
        for size in SIZES {
            for x in 0..=g.cols - size.cells() {
                for y in 0..g.rows {
                    let (l, t) = g.corner((x, y), size);
                    assert_eq!(g.nearest(&[], (l + 60, t - 70), size), Some((x, y)), "a little beside it");
                }
            }
        }
        let c = g.corner((0, 1), Size::Small);
        let to = g.nearest(&taken, c, Size::Small).unwrap();
        assert!(!taken.iter().any(|t| meet(*t, (to, Size::Small))) && to != (0, 1));
        assert_eq!(g.nearest(&taken, (-5000, 9000), Size::Medium), Some((6, 3)), "never off the screen");
        let full: Vec<_> = g.free(&[], Size::Small).map(|c| (c, Size::Small)).collect();
        assert_eq!((full.len(), g.nearest(&full, (0, 0), Size::Small)), (32, None));
    }
}
