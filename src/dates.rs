//! Calendar sums, dates in the user's own language, and how the days of a month are drawn.
use crate::{app::App, gfx::*, win::wide};
use windows::{
    Win32::{
        Foundation::SYSTEMTIME,
        Globalization::*,
        Graphics::Direct2D::{D2D1_ELLIPSE, ID2D1RenderTarget},
    },
    core::*,
};
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Month {
    pub year: i32,
    pub month: i32, // 1 to 12
}

impl Month {
    pub fn add(self, n: i32) -> Self {
        let m = self.year * 12 + self.month - 1 + n;
        Self { year: m.div_euclid(12), month: m.rem_euclid(12) + 1 }
    }

    pub fn days(self) -> i32 {
        match self.month {
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// Weekday of the first day, 0 is Monday.
    pub fn starts(self) -> i32 {
        // Zeller's congruence counts January and February with the year before, and Saturday as 0.
        let (y, m) = if self.month < 3 { (self.year - 1, self.month + 12) } else { (self.year, self.month) };
        (1 + 13 * (m + 1) / 5 + y + y / 4 - y / 100 + y / 400 + 5).rem_euclid(7)
    }

    /// The 42 days a calendar page shows, and whether each belongs to this month. Weeks start on `first`.
    pub fn page(self, first: i32) -> Vec<(i32, bool)> {
        let (before, own, last) = ((self.starts() - first).rem_euclid(7), self.days(), self.add(-1).days());
        (0..42).map(|i| i - before + 1).map(|d| if d < 1 { (last + d, false) } else if d > own { (d - own, false) } else { (d, true) }).collect()
    }

    /// In how many weeks its days lie.
    pub fn weeks(self, first: i32) -> i32 {
        ((self.starts() - first).rem_euclid(7) + self.days() + 6) / 7
    }

    /// For example "December 2026".
    pub fn title(self) -> String {
        name(&SYSTEMTIME { wYear: self.year as u16, wMonth: self.month as u16, wDay: 1, ..Default::default() }, "MMMM yyyy")
    }
}

pub fn name(t: &SYSTEMTIME, format: &str) -> String {
    let mut b = [0u16; 80];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(t), PCWSTR(wide(format).as_ptr()), Some(&mut b), PCWSTR::null()) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

fn local(what: u32) -> String {
    let mut b = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut b)) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

/// The day weeks start on, 0 is Monday.
pub fn first_day() -> i32 {
    local(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(6)
}

/// Short names of the days, Monday first.
pub fn day_names() -> Vec<String> {
    (0..7).map(|i| local(LOCALE_SSHORTESTDAYNAME1 + i)).collect()
}

/// How long ago something was, in as few letters as possible.
pub fn ago(seconds: i64) -> String {
    match seconds / 60 {
        ..1 => "now".into(),
        m @ 1..60 => format!("{m}m ago"),
        m @ 60..1440 => format!("{}h ago", m / 60),
        m @ 1440..2880 => format!("{} day ago", m / 1440),
        m => format!("{} days ago", m / 1440),
    }
}

/// Where the days of a month are drawn, before scaling.
pub struct Sheet {
    pub left: f32,
    pub column: f32,
    pub names: (f32, f32, f32), // top, bottom and font size of the names of the days
    pub top: f32,
    pub row: f32,
    pub font: f32,
    pub dot: f32,     // radius of the circle around today
    pub others: bool, // also the days before and after the month
}

/// The days of a month below their names, `today` in a red circle.
pub fn draw(g: &Gfx, rt: &ID2D1RenderTarget, s: f32, light: bool, m: Month, today: Option<i32>, p: &Sheet) -> Result<()> {
    let tone = |a: f32| brush(rt, App::ink_on(light, a));
    let (ink, soft, faint) = (tone(1.0)?, tone(0.62)?, tone(0.32)?);
    let (red, white) = (brush(rt, rgba(1.0, 0.27, 0.23, 1.0))?, brush(rt, rgba(1.0, 1.0, 1.0, 1.0))?);
    let (name, day, bold) = (g.font(p.names.2 * s, 400)?, g.font(p.font * s, 400)?, g.font(p.font * s, 650)?);
    let cell = |i: usize, t: f32, b: f32| rect((p.left + p.column * i as f32) * s, t * s, (p.left + p.column * (i + 1) as f32) * s, b * s);
    let (first, names) = (first_day(), day_names());
    for i in 0..7 {
        text(rt, &name, &names[(first as usize + i) % 7], cell(i, p.names.0, p.names.1), &soft, Align::Center);
    }
    for (i, (d, own)) in m.page(first).into_iter().enumerate().filter(|(_, d)| d.1 || p.others) {
        let y = p.top + p.row * (i / 7) as f32;
        let (r, now) = (cell(i % 7, y, y + p.row), own && today == Some(d));
        if now {
            let e = D2D1_ELLIPSE { point: Vector2 { X: (r.left + r.right) / 2.0, Y: (r.top + r.bottom) / 2.0 }, radiusX: p.dot * s, radiusY: p.dot * s };
            unsafe { rt.FillEllipse(&e, &red) };
        }
        text(rt, if now { &bold } else { &day }, &d.to_string(), r, if now { &white } else if own { &ink } else { &faint }, Align::Center);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_are_right() {
        let m = |year, month| Month { year, month };
        // Known days: 1 January 2000 was a Saturday, 1 December 2026 a Tuesday, 1 February 2024 a Thursday.
        assert_eq!((m(2000, 1).starts(), m(2026, 12).starts(), m(2024, 2).starts()), (5, 1, 3));
        assert_eq!((m(2024, 2).days(), m(2026, 2).days(), m(1900, 2).days(), m(2000, 2).days()), (29, 28, 28, 29));
        assert_eq!((m(2026, 12).add(1), m(2026, 1).add(-1), m(2026, 12).add(-24)), (m(2027, 1), m(2025, 12), m(2024, 12)));
        // Every month must start the day after the one before it ended.
        for i in 0..4800 {
            let (a, b) = (m(1900, 1).add(i), m(1900, 1).add(i + 1));
            assert_eq!((a.starts() + a.days()) % 7, b.starts(), "{a:?}");
        }
    }

    #[test]
    fn a_page_holds_the_whole_month_in_order() {
        for first in 0..7 {
            for i in 0..60 {
                let m = Month { year: 2024, month: 1 }.add(i);
                let p = m.page(first);
                assert_eq!(p.len(), 42);
                let own: Vec<i32> = p.iter().filter(|d| d.1).map(|d| d.0).collect();
                assert_eq!(own, (1..=m.days()).collect::<Vec<_>>());
                let at = p.iter().position(|d| *d == (1, true)).unwrap() as i32;
                assert!(at < 7);
                assert_eq!((first + at) % 7, m.starts());
                assert_eq!(p.iter().rposition(|d| d.1).unwrap() as i32 / 7 + 1, m.weeks(first));
            }
        }
    }

    #[test]
    fn times_are_short() {
        let t: Vec<String> = [0, 59, 60, 3599, 3600, 86399, 86400, 200000].map(ago).into();
        assert_eq!(t, ["now", "now", "1m ago", "59m ago", "1h ago", "23h ago", "1 day ago", "2 days ago"]);
    }
}
