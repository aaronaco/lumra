//! A notification as a card of glass, the same in Notification Center and as a banner.
use crate::{app::App, dates, gfx::*, notes::{self, Note}};
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::IDWriteTextFormat,
    },
    core::*,
};
use windows_numerics::Vector2;

pub const W: f32 = 356.0; // with a margin of 8 on both sides
pub const M: f32 = 8.0;
pub const ICON: f32 = 36.0;

pub fn tall(lines: u32) -> f32 {
    40.0 + 16.0 * lines.max(1) as f32
}

/// The lines of text it gets. `f` is `small` before scaling.
pub fn lines(g: &Gfx, f: &IDWriteTextFormat, n: &Note) -> u32 {
    line_count(g, f, &n.body, W - 2.0 * M - 72.0).min(2)
}
pub fn small(g: &Gfx, s: f32) -> Result<IDWriteTextFormat> {
    g.font_cut(12.5 * s, 400)
}

/// A colour without glass, for small things that lie on top of a card.
fn solid(light: bool) -> D2D1_COLOR_F {
    if light { rgba(0.93, 0.93, 0.95, 0.97) } else { rgba(0.27, 0.27, 0.30, 0.97) }
}

/// The cross that clears lies over the corner of a card.
pub fn cross_at(r: &D2D_RECT_F) -> D2D_RECT_F {
    rect(r.left - 6.0, r.top - 6.0, r.left + 17.0, r.top + 17.0)
}

/// Draws it. `at` is the corner of the card, scaled.
pub fn cross(g: &Gfx, to: &Canvas, at: (f32, f32), s: f32, light: bool, hot: bool) -> Result<()> {
    let n = (20.0 * s).round();
    let look = light != hot; // the other colour while the mouse is on it
    let p = g.sprite(n as i32, n as i32, |rt| unsafe {
        let e = D2D1_ELLIPSE { point: Vector2 { X: n / 2.0, Y: n / 2.0 }, radiusX: n / 2.0 - 1.0, radiusY: n / 2.0 - 1.0 };
        rt.FillEllipse(&e, &brush(rt, solid(look))?);
        rt.DrawEllipse(&e, &brush(rt, rgba(0.0, 0.0, 0.0, 0.25))?, 1.0, None);
        text(rt, &g.icon_font(8.5 * s)?, "\u{E711}", rect(0.0, 0.0, n, n), &brush(rt, App::ink_on(look, 1.0))?, Align::Center);
        Ok(())
    })?;
    to.put(&p, (at.0 - 4.0 * s).round(), (at.1 - 4.0 * s).round(), n, n);
    Ok(())
}

/// The glass of a card, scaled: the edges of a stack first, so the card itself lies on top of them.
pub fn panes(r: &D2D_RECT_F, stack: usize, corner: f32, s: f32) -> Vec<(D2D_RECT_F, f32)> {
    let one = |k: usize| {
        let (i, d) = (9.0 * k as f32, 6.0 * k as f32);
        let top = if k == 0 { r.top } else { r.bottom - 30.0 };
        (rect((r.left + i) * s, top * s, (r.right - i) * s, (r.bottom + d) * s), curve(corner, r, s).min((r.bottom + d - top) * s / 2.0))
    };
    (0..=stack).rev().map(one).collect()
}

/// The radius for a card of this size.
fn curve(corner: f32, r: &D2D_RECT_F, s: f32) -> f32 {
    corner.min((r.bottom - r.top) * s / 2.0)
}

/// The fonts and colours of cards. The place that is drawn on begins at the corner of a card.
pub struct Kit<'a> {
    rt: &'a ID2D1RenderTarget,
    g: &'a Gfx,
    s: f32,
    light: bool,
    corner: f32,
    pub name: IDWriteTextFormat,
    pub small: IDWriteTextFormat,
    pub time: IDWriteTextFormat,
    pub ink: ID2D1SolidColorBrush,
    pub soft: ID2D1SolidColorBrush,
    pub warm: ID2D1SolidColorBrush,
}

pub fn round(r: D2D_RECT_F, k: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: r, radiusX: k, radiusY: k }
}

impl<'a> Kit<'a> {
    /// `corner` is scaled already.
    pub fn new(rt: &'a ID2D1RenderTarget, g: &'a Gfx, s: f32, light: bool, corner: f32) -> Result<Self> {
        let ink = |a| brush(rt, App::ink_on(light, a));
        Ok(Self { rt, g, s, light, corner, name: g.font_cut(13.0 * s, 600)?, small: small(g, s)?, time: g.font(11.5 * s, 400)?, ink: ink(1.0)?, soft: ink(0.62)?, warm: ink(0.07)? })
    }

    fn big(&self, l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
        rect(l * self.s, t * self.s, r * self.s, b * self.s)
    }

    /// The edges of a card, and of the stack it lies on.
    pub fn sheet(&self, r: &D2D_RECT_F, stack: usize) -> Result<()> {
        let (rt, s, light, c) = (self.rt, self.s, self.light, curve(self.corner, r, self.s));
        let (w, h) = ((r.right - r.left) * s, (r.bottom - r.top) * s);
        unsafe {
            for k in (1..=stack).rev() {
                let (i, d) = (9.0 * k as f32 * s, 6.0 * k as f32 * s);
                rt.PushAxisAlignedClip(&rect(0.0, h + d - 6.0 * s, w, h + d + 1.0), D2D1_ANTIALIAS_MODE_ALIASED);
                let e = rect(i + 0.5, 0.5, w - i - 0.5, h + d - 0.5);
                rt.FillRoundedRectangle(&round(e, c), &brush(rt, rgba(0.0, 0.0, 0.0, if light { 0.05 } else { 0.12 } * k as f32))?);
                rt.DrawRoundedRectangle(&round(e, c), &brush(rt, rgba(1.0, 1.0, 1.0, if light { 0.55 } else { 0.2 }))?, 1.0, None);
                rt.PopAxisAlignedClip();
            }
            // fully clear pixels would let clicks through
            rt.FillRoundedRectangle(&round(rect(0.0, 0.0, w, h), c), &brush(rt, rgba(0.0, 0.0, 0.0, 0.012))?);
        }
        panel_edge(rt, w, h, c, light)
    }

    /// The whole card a little darker, while the mouse is on it.
    pub fn hot(&self, r: &D2D_RECT_F) {
        let all = self.big(0.0, 0.0, r.right - r.left, r.bottom - r.top);
        unsafe { self.rt.FillRoundedRectangle(&round(all, curve(self.corner, r, self.s)), &self.warm) };
    }

    /// Title, text and time, with room for the icon. `more` tells how many others lie below.
    pub fn note(&self, r: &D2D_RECT_F, o: &Note, lines: u32, more: usize) -> Result<()> {
        let (rt, w, h) = (self.rt, r.right - r.left, r.bottom - r.top);
        let title = if o.title.is_empty() { &o.name } else { &o.title };
        text(rt, &self.time, &dates::ago(notes::now() - o.time), self.big(w - 90.0, 10.0, w - 14.0, 28.0), &self.soft, Align::Right);
        text(rt, &self.name, title, self.big(58.0, 10.0, w - 78.0, 28.0), &self.ink, Align::Left);
        let body = if o.body.is_empty() { &o.name } else { &o.body };
        paragraph(rt, &self.small, body, self.big(58.0, 28.5, w - 14.0, 29.5 + 16.0 * lines.max(1) as f32), 16.0 * self.s, &self.ink);
        if more > 0 {
            let more = format!("{more} more");
            let k = text_width(self.g, &self.time, &more)? / self.s + 16.0;
            let at = self.big(w - k - 8.0, h - 23.0, w - 8.0, h - 5.0);
            unsafe { rt.FillRoundedRectangle(&round(at, 9.0 * self.s), &brush(rt, solid(self.light))?) };
            text(rt, &self.time, &more, at, &self.ink, Align::Center);
        }
        Ok(())
    }
}

/// Where the icon goes on a card with this place, before scaling.
pub fn icon_at(r: &D2D_RECT_F) -> (f32, f32) {
    (r.left + 12.0, (r.top + r.bottom) / 2.0 - ICON / 2.0)
}
