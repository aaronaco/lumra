//! How the days of a month are drawn, for Notification Center and the widgets.
use crate::{app::App, dates::*, gfx::*};
use windows::{Win32::Graphics::Direct2D::{D2D1_ELLIPSE, ID2D1RenderTarget}, core::*};
use windows_numerics::Vector2;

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
