//! The rulers of the document editor, drawn as Euro-Office draws them (sdkjs
//! word/Drawing/Rulers.js with the colours of `--canvas-ruler-*`).
//!
//! The horizontal ruler stands above the page area and the vertical one at its left. Each is a
//! 25 px strip with a 13 px band (6 .. 19 px) that is white inside the margins and grey outside
//! them, with ticks every quarter of a centimetre (an eighth of an inch, a twelfth of an inch in
//! points), a longer tick at the half and the numbers counted from the margin edge outwards.
//! The horizontal one also shows the indent markers and the tab stops of the paragraph.
//!
//! The widgets keep no state. The view passes the numbers every frame; see [`Page`] and
//! [`Paragraph`]. [`hit`] says what a point on the horizontal ruler is (a marker, a tab stop,
//! a margin edge, empty ruler), and the view does the dragging with it.
//!
//! ```text
//! // above the page area, in a row with the vertical ruler's corner box
//! ui::ruler::hruler(&page, Some(&para), &opts, &chrome)
//! // at the left of the page area
//! ui::ruler::vruler(&page, &opts, &chrome)
//! ```

use crate::theme::Chrome;
use gpui::{canvas, fill, point, prelude::*, px, size, Bounds, Div, Pixels, SharedString, TextRun, Window};

/// Pixels per millimetre at 100% (96 dpi), `g_dKoef_mm_to_pix`.
pub const PX_PER_MM: f32 = 96.0 / 25.4;
/// The strip's thickness and the band inside it (px at 100% of the interface scale).
pub const STRIP: f32 = 25.0;
pub const BAND_TOP: f32 = 6.0;
pub const BAND_BOTTOM: f32 = 19.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Cm,
    Inch,
    Point,
}

/// The kinds of tick the ruler draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TickKind {
    /// A short tick (a quarter of a centimetre, an eighth of an inch, a twelfth of an inch)
    Small,
    /// The longer tick at the half
    Half,
    /// A number: whole centimetres or inches, or points counted in 36s
    Number(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tick {
    /// Distance from the margin edge in px, negative towards the page edge
    pub at: f32,
    pub kind: TickKind,
}

/// Where the ticks of a ruler fall, from the zero line (the margin edge) `left` px to the
/// negative side and `right` px to the positive side. `px_per_mm` includes zoom and scale.
/// This is Rulers.js's `drawLayoutMM`, `drawLayoutInch` and `drawLayoutPt`.
pub fn ticks(unit: Unit, px_per_mm: f32, left: f32, right: f32) -> Vec<Tick> {
    let (step, cycle) = match unit {
        Unit::Cm => (10.0 * px_per_mm / 4.0, 4),
        Unit::Inch => (25.4 * px_per_mm / 8.0, 8),
        Unit::Point => (25.4 * px_per_mm / 12.0, 12),
    };
    let mut out = Vec::new();
    for dir in [1.0f32, -1.0] {
        let room = if dir > 0.0 { right } else { left };
        // The last tick that still fits; the zero line itself is the edge of the margin
        let n = (room / step + 1e-3) as i32;
        let count = if dir > 0.0 { n - 1 } else { n };
        let (mut index, mut num) = (0, 0);
        for i in 1..=count.max(0) {
            index += 1;
            if index == cycle {
                index = 0;
            }
            let at = dir * step * i as f32;
            let kind = match unit {
                Unit::Cm => match index {
                    0 => {
                        num += 1;
                        Some(TickKind::Number(num))
                    }
                    2 => Some(TickKind::Half),
                    _ => (step > 7.0).then_some(TickKind::Small),
                },
                Unit::Inch => match index {
                    0 => {
                        num += 1;
                        Some(TickKind::Number(num))
                    }
                    4 => Some(TickKind::Half),
                    _ => (step > 8.0).then_some(TickKind::Small),
                },
                Unit::Point => match index {
                    0 | 6 => {
                        num += 1;
                        Some(TickKind::Number(num * 36))
                    }
                    _ => (step > 5.0).then_some(TickKind::Small),
                },
            };
            if let Some(kind) = kind {
                out.push(Tick { at, kind });
            }
        }
    }
    out
}

/// The page as the ruler sees it, along the ruler's own axis (the width for the horizontal
/// ruler, the height for the vertical one).
#[derive(Clone, Copy, Debug)]
pub struct Page {
    /// Where the page starts, in px from the ruler's start. Negative when scrolled past.
    pub start: f32,
    /// Size of the page and the two margins, in mm
    pub length_mm: f32,
    pub margin_a_mm: f32,
    pub margin_b_mm: f32,
}

/// What the paragraph under the caret gives the horizontal ruler, all in mm. The left indent
/// and the right indent are measured from the margins; the first line is relative to the left
/// indent (negative hangs).
#[derive(Clone, Debug, Default)]
pub struct Paragraph {
    pub left_mm: f32,
    pub first_line_mm: f32,
    pub right_mm: f32,
    pub tabs: Vec<(f32, TabKind)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabKind {
    Left,
    Center,
    Right,
    Decimal,
}

/// Which marker of the paragraph and where its tip is, in px from the ruler's start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Marker {
    FirstLine,
    Hanging,
    Left,
    Right,
}

impl Paragraph {
    /// The markers' x positions for the page (px from the ruler's start).
    pub fn markers(&self, page: &Page, px_per_mm: f32) -> [(Marker, f32); 4] {
        let k = px_per_mm;
        let ml = page.start + page.margin_a_mm * k;
        let right = page.start + (page.length_mm - page.margin_b_mm) * k;
        [
            (Marker::FirstLine, ml + (self.left_mm + self.first_line_mm) * k),
            (Marker::Hanging, ml + self.left_mm * k),
            (Marker::Left, ml + self.left_mm * k),
            (Marker::Right, right - self.right_mm * k),
        ]
    }
}

/// What is under a point of the horizontal ruler.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// One of the paragraph's indent markers
    Marker(Marker),
    /// The tab stop with this index in [`Paragraph::tabs`]
    Tab(usize),
    /// The edge between the grey margin and the white band (left or right of the text area)
    MarginLeft,
    MarginRight,
    /// The white band between the margins, where a click adds a tab stop
    Band,
    Nothing,
}

/// What is at (`x`, `y`) on the horizontal ruler, both in px from the ruler's top left corner.
/// The shapes are those [`hruler`] draws: the first line marker at the top (0 .. 6.5), the
/// hanging and right markers at the bottom of the band (13 .. 19.5), the left indent box under
/// them (19.5 .. 24), the tab stops in the band, 4.5 px either side of their line.
pub fn hit(page: &Page, para: Option<&Paragraph>, o: &Options, x: f32, y: f32) -> Hit {
    let (s, k) = (o.scale, o.px_per_mm);
    let w = 4.5 * s;
    if let Some(p) = para {
        let m = p.markers(page, k);
        let near = |mx: f32| (x - mx).abs() <= w;
        if y <= 6.5 * s && near(m[0].1) {
            return Hit::Marker(Marker::FirstLine);
        }
        if (19.5 * s..=24.0 * s).contains(&y) && near(m[2].1) {
            return Hit::Marker(Marker::Left);
        }
        if (13.0 * s..19.5 * s).contains(&y) {
            if near(m[3].1) {
                return Hit::Marker(Marker::Right);
            }
            if near(m[1].1) {
                return Hit::Marker(Marker::Hanging);
            }
        }
        if (BAND_TOP * s..=BAND_BOTTOM * s).contains(&y) {
            let ml = page.start + page.margin_a_mm * k;
            for (i, (mm, _)) in p.tabs.iter().enumerate() {
                if (x - (ml + mm * k)).abs() <= w {
                    return Hit::Tab(i);
                }
            }
        }
    }
    if !(BAND_TOP * s..=BAND_BOTTOM * s).contains(&y) {
        return Hit::Nothing;
    }
    let ml = page.start + page.margin_a_mm * k;
    let mr = page.start + (page.length_mm - page.margin_b_mm) * k;
    if (x - ml).abs() <= 2.0 * s {
        Hit::MarginLeft
    } else if (x - mr).abs() <= 2.0 * s {
        Hit::MarginRight
    } else if x > ml && x < mr {
        Hit::Band
    } else {
        Hit::Nothing
    }
}

/// The next tab type when the corner box is pressed: left, centre, right, decimal, left.
pub fn next_tab_kind(k: TabKind) -> TabKind {
    match k {
        TabKind::Left => TabKind::Center,
        TabKind::Center => TabKind::Right,
        TabKind::Right => TabKind::Decimal,
        TabKind::Decimal => TabKind::Left,
    }
}

/// How the rulers are drawn.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub unit: Unit,
    /// Pixels per millimetre: [`PX_PER_MM`] times the zoom times the interface scale
    pub px_per_mm: f32,
    /// The interface scale (sizes of the strip, the markers and the numbers)
    pub scale: f32,
}

impl Options {
    pub fn new(unit: Unit, zoom: f32, scale: f32) -> Options {
        Options { unit, px_per_mm: PX_PER_MM * zoom * scale, scale }
    }
}

/// A rectangle of the given colour; `a` is along the ruler, `b` across it.
fn bar(window: &mut Window, horizontal: bool, o: (f32, f32), a: f32, b: f32, w: f32, h: f32, col: gpui::Rgba) {
    let (x, y, bw, bh) = if horizontal { (a, b, w, h) } else { (b, a, h, w) };
    window.paint_quad(fill(
        Bounds { origin: point(px(o.0 + x), px(o.1 + y)), size: size(px(bw.max(0.0)), px(bh.max(0.0))) },
        col,
    ));
}

/// The strip with the margins, ticks and numbers; the part the two rulers have in common.
fn draw_strip(
    window: &mut Window,
    cx: &mut gpui::App,
    b: Bounds<Pixels>,
    horizontal: bool,
    page: &Page,
    o: &Options,
    c: &Chrome,
) {
    let s = o.scale;
    let k = o.px_per_mm;
    let org = (f32::from(b.origin.x), f32::from(b.origin.y));
    let len = if horizontal { f32::from(b.size.width) } else { f32::from(b.size.height) };
    let (top, bot) = (s * BAND_TOP, s * BAND_BOTTOM);
    let band = bot - top;
    // Ground
    bar(window, horizontal, org, 0.0, 0.0, len, s * STRIP, c.canvas);
    let p0 = page.start;
    let p1 = page.start + page.length_mm * k;
    let ma = page.start + page.margin_a_mm * k;
    let mb = page.start + (page.length_mm - page.margin_b_mm) * k;
    let clip = |a: f32, z: f32| (a.max(0.0), z.min(len));
    // Grey outside the margins, white between them, a line around the band
    for (a, z, col) in [(p0, ma, c.ruler_margin), (ma, mb, c.ruler_bg), (mb, p1, c.ruler_margin)] {
        let (a, z) = clip(a, z);
        if z > a {
            bar(window, horizontal, org, a, top, z - a, band, col);
        }
    }
    let (a, z) = clip(p0, p1);
    if z > a {
        let line = s.max(1.0).round();
        bar(window, horizontal, org, a, top, z - a, line, c.ruler_border);
        bar(window, horizontal, org, a, bot - line, z - a, line, c.ruler_border);
    }
    // Ticks and numbers from the first margin edge outwards
    let mid = (top + bot) / 2.0;
    let (short, long) = (1.5 * s, 2.5 * s);
    let font = window.text_style().font();
    let fsz = px(s * 8.0);
    for t in ticks(o.unit, k, ma - p0, p1 - ma) {
        let at = ma + t.at;
        if at < 0.0 || at > len {
            continue;
        }
        match t.kind {
            TickKind::Small => bar(window, horizontal, org, at, mid - short, 1.0, 2.0 * short, c.ruler_mark),
            TickKind::Half => bar(window, horizontal, org, at, mid - long, 1.0, 2.0 * long, c.ruler_mark),
            TickKind::Number(n) => {
                let txt = SharedString::from(n.to_string());
                let run = TextRun { len: txt.len(), font: font.clone(), color: c.ruler_mark.into(), background_color: None, underline: None, strikethrough: None };
                let shaped = window.text_system().shape_line(txt, fsz, &[run], None);
                let w = f32::from(shaped.width);
                let origin = if horizontal {
                    point(px(org.0 + at - w / 2.0), px(org.1 + bot - 3.0 * s - 8.0 * s * 0.9))
                } else {
                    point(px(org.0 + mid - w / 2.0), px(org.1 + at - 5.0 * s))
                };
                let _ = shaped.paint(origin, px(s * 10.0), gpui::TextAlign::Left, None, window, cx);
            }
        }
    }
}

/// A 1 px outline triangle (filled with the ruler colour) for a marker. `pts` are in px.
fn triangle(window: &mut Window, pts: [(f32, f32); 3], fill_col: gpui::Rgba, line: gpui::Rgba) {
    for (col, grow) in [(line, 0.0f32), (fill_col, 1.0)] {
        // The outline is the same triangle drawn a pixel larger underneath
        let (cx0, cy0) = ((pts[0].0 + pts[1].0 + pts[2].0) / 3.0, (pts[0].1 + pts[1].1 + pts[2].1) / 3.0);
        let mut p = gpui::PathBuilder::fill();
        for (i, (x, y)) in pts.iter().enumerate() {
            let (dx, dy) = (x - cx0, y - cy0);
            let n = (dx * dx + dy * dy).sqrt().max(0.001);
            let g = if grow == 0.0 { 1.0 } else { -0.5 };
            let q = point(px(x + dx / n * g), px(y + dy / n * g));
            if i == 0 {
                p.move_to(q)
            } else {
                p.line_to(q)
            }
        }
        p.close();
        if let Ok(path) = p.build() {
            window.paint_path(path, col);
        }
    }
}

/// The horizontal ruler. Make it the width of the page area; it is `STRIP * scale` tall.
/// `origin` receives where the ruler's top left corner is in the window each frame, so that
/// the view can turn a pointer position into the ruler's own px for [`hit`].
pub fn hruler(page: &Page, para: Option<&Paragraph>, o: &Options, c: &Chrome, origin: std::rc::Rc<std::cell::Cell<(f32, f32)>>) -> Div {
    let (page, o, c, para) = (*page, *o, *c, para.cloned());
    gpui::div().h(px(o.scale * STRIP)).w_full().flex_none().child(
        canvas(
            move |b, _, _| origin.set((f32::from(b.origin.x), f32::from(b.origin.y))),
            move |b, _, window, cx| {
                draw_strip(window, cx, b, true, &page, &o, &c);
                let Some(para) = para else { return };
                let s = o.scale;
                let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
                // Tab stops: a small angle at the lower edge of the band
                let base = y0 + s * BAND_BOTTOM - 2.0 * s;
                let ml = page.start + page.margin_a_mm * o.px_per_mm;
                for (mm, kind) in &para.tabs {
                    let x = x0 + ml + mm * o.px_per_mm;
                    let col = c.ruler_handle;
                    let (h, foot) = (6.0 * s, 4.0 * s);
                    let q = |window: &mut Window, ax: f32, ay: f32, w: f32, hh: f32| {
                        window.paint_quad(fill(Bounds { origin: point(px(ax), px(ay)), size: size(px(w), px(hh)) }, col));
                    };
                    q(window, x, base - h, 1.0, h);
                    match kind {
                        TabKind::Left => q(window, x, base - 1.0, foot, 1.0),
                        TabKind::Right => q(window, x - foot + 1.0, base - 1.0, foot, 1.0),
                        TabKind::Center => q(window, x - foot / 2.0, base - 1.0, foot, 1.0),
                        TabKind::Decimal => {
                            q(window, x - foot / 2.0, base - 1.0, foot, 1.0);
                            q(window, x + 2.0 * s, base - 3.0 * s, 1.0 * s.max(1.0), 1.0 * s.max(1.0));
                        }
                    }
                }
                // The indent markers: first line (down), hanging and right (up), left (box)
                let w = 4.5 * s;
                let (outline, body) = (c.ruler_handle, c.ruler_bg);
                for (m, x) in para.markers(&page, o.px_per_mm) {
                    let x = x0 + x;
                    match m {
                        Marker::FirstLine => triangle(window, [(x - w, y0 + 0.5 * s), (x + w, y0 + 0.5 * s), (x, y0 + 6.0 * s)], body, outline),
                        Marker::Hanging => triangle(window, [(x - w, y0 + 19.0 * s), (x + w, y0 + 19.0 * s), (x, y0 + 13.0 * s)], body, outline),
                        Marker::Right => triangle(window, [(x - w, y0 + 19.0 * s), (x + w, y0 + 19.0 * s), (x, y0 + 13.0 * s)], body, outline),
                        Marker::Left => {
                            window.paint_quad(fill(Bounds { origin: point(px(x - w), px(y0 + 19.5 * s)), size: size(px(2.0 * w), px(4.0 * s)) }, outline));
                            window.paint_quad(fill(Bounds { origin: point(px(x - w + 1.0), px(y0 + 20.5 * s)), size: size(px(2.0 * w - 2.0), px(2.0 * s)) }, body));
                        }
                    }
                }
            },
        )
        .size_full(),
    )
}

/// The vertical ruler. Make it the height of the page area; it is `STRIP * scale` wide. The
/// numbers stand upright (Euro-Office turns them).
pub fn vruler(page: &Page, o: &Options, c: &Chrome) -> Div {
    let (page, o, c) = (*page, *o, *c);
    // The canvas is absolute so that it takes the height the strip is stretched to; a
    // percentage height of a stretched flex item is not resolved
    gpui::div().w(px(o.scale * STRIP)).h_full().flex_none().relative().child(
        canvas(|_, _, _| {}, move |b, _, window, cx| draw_strip(window, cx, b, false, &page, &o, &c))
            .absolute()
            .inset_0(),
    )
}

/// The small box at the corner of the two rulers, where the tab type is chosen. It shows the
/// type's glyph (an L for a left tab).
pub fn corner(kind: TabKind, o: &Options, c: &Chrome) -> Div {
    let (o, c) = (*o, *c);
    gpui::div().w(px(o.scale * STRIP)).h(px(o.scale * STRIP)).flex_none().child(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let s = o.scale;
                let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
                let q = |window: &mut Window, ax: f32, ay: f32, w: f32, h: f32, col| {
                    window.paint_quad(fill(Bounds { origin: point(px(ax), px(ay)), size: size(px(w), px(h)) }, col));
                };
                // The box: 13 px with a 1 px line
                let (bx, by, bs) = (x + s * 6.0, y + s * 6.0, s * 13.0);
                q(window, bx, by, bs, bs, c.ruler_handle);
                q(window, bx + 1.0, by + 1.0, bs - 2.0, bs - 2.0, c.ruler_bg);
                // The glyph
                let (gx, gy) = (bx + s * 4.0, by + s * 3.0);
                q(window, gx, gy, 2.0 * s, 6.0 * s, c.ruler_handle);
                match kind {
                    TabKind::Left => q(window, gx, gy + 4.0 * s, 5.0 * s, 2.0 * s, c.ruler_handle),
                    TabKind::Right => q(window, gx - 3.0 * s, gy + 4.0 * s, 5.0 * s, 2.0 * s, c.ruler_handle),
                    TabKind::Center => q(window, gx - 1.5 * s, gy + 4.0 * s, 5.0 * s, 2.0 * s, c.ruler_handle),
                    TabKind::Decimal => {
                        q(window, gx - 1.5 * s, gy + 4.0 * s, 5.0 * s, 2.0 * s, c.ruler_handle);
                        q(window, gx + 3.0 * s, gy + 1.0 * s, 1.5 * s, 1.5 * s, c.ruler_handle);
                    }
                }
            },
        )
        .size_full(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(t: &[Tick], f: impl Fn(&TickKind) -> bool) -> usize {
        t.iter().filter(|t| f(&t.kind)).count()
    }

    #[test]
    fn centimetres_number_every_fourth_tick_with_a_half_between() {
        // 5 cm to the right of the margin at 100%: numbers 1..4 (the 5th is at the edge)
        let t = ticks(Unit::Cm, PX_PER_MM, 0.0, 5.0 * 10.0 * PX_PER_MM);
        let nums: Vec<u32> = t.iter().filter_map(|t| if let TickKind::Number(n) = t.kind { Some(n) } else { None }).collect();
        assert_eq!(nums, vec![1, 2, 3, 4]);
        assert_eq!(count(&t, |k| *k == TickKind::Half), 5);
        // two quarter ticks per centimetre
        assert_eq!(count(&t, |k| *k == TickKind::Small), 10);
    }

    #[test]
    fn the_left_side_counts_outwards_from_the_margin() {
        let t = ticks(Unit::Cm, PX_PER_MM, 3.2 * 10.0 * PX_PER_MM, 0.0);
        assert!(t.iter().all(|t| t.at < 0.0));
        let n: Vec<u32> = t.iter().filter_map(|t| if let TickKind::Number(n) = t.kind { Some(n) } else { None }).collect();
        assert_eq!(n, vec![1, 2, 3]);
        let first = t.iter().find(|t| t.kind == TickKind::Number(1)).unwrap();
        assert!((first.at + 10.0 * PX_PER_MM).abs() < 0.01);
    }

    #[test]
    fn small_ticks_are_left_out_when_they_would_crowd() {
        // At 20% a quarter centimetre is 1.9 px
        let t = ticks(Unit::Cm, PX_PER_MM * 0.2, 0.0, 400.0);
        assert_eq!(count(&t, |k| *k == TickKind::Small), 0);
        assert!(count(&t, |k| *k == TickKind::Half) > 0);
    }

    #[test]
    fn inches_and_points_use_their_own_divisions() {
        let t = ticks(Unit::Inch, PX_PER_MM, 0.0, 3.0 * 96.0);
        assert_eq!(count(&t, |k| matches!(k, TickKind::Number(_))), 2);
        assert_eq!(count(&t, |k| *k == TickKind::Half), 3);
        let p = ticks(Unit::Point, PX_PER_MM, 0.0, 2.0 * 96.0);
        let nums: Vec<u32> = p.iter().filter_map(|t| if let TickKind::Number(n) = t.kind { Some(n) } else { None }).collect();
        assert_eq!(nums, vec![36, 72, 108]);
    }

    #[test]
    fn markers_follow_the_margin_and_the_indents() {
        let page = Page { start: 100.0, length_mm: 210.0, margin_a_mm: 25.0, margin_b_mm: 20.0 };
        let para = Paragraph { left_mm: 10.0, first_line_mm: -5.0, right_mm: 4.0, tabs: vec![] };
        let k = 2.0;
        let m = para.markers(&page, k);
        assert_eq!(m[0], (Marker::FirstLine, 100.0 + (25.0 + 5.0) * k));
        assert_eq!(m[1].1, 100.0 + 35.0 * k);
        assert_eq!(m[3], (Marker::Right, 100.0 + (210.0 - 20.0 - 4.0) * k));
    }

    #[test]
    fn hit_finds_markers_tabs_margins_and_the_band() {
        let page = Page { start: 0.0, length_mm: 210.0, margin_a_mm: 25.0, margin_b_mm: 20.0 };
        let para = Paragraph { left_mm: 10.0, first_line_mm: 5.0, right_mm: 0.0, tabs: vec![(60.0, TabKind::Left)] };
        let o = Options { unit: Unit::Cm, px_per_mm: 2.0, scale: 1.0 };
        let m = para.markers(&page, 2.0);
        assert_eq!(hit(&page, Some(&para), &o, m[0].1, 3.0), Hit::Marker(Marker::FirstLine));
        assert_eq!(hit(&page, Some(&para), &o, m[1].1, 16.0), Hit::Marker(Marker::Hanging));
        assert_eq!(hit(&page, Some(&para), &o, m[2].1, 21.0), Hit::Marker(Marker::Left));
        assert_eq!(hit(&page, Some(&para), &o, m[3].1, 16.0), Hit::Marker(Marker::Right));
        assert_eq!(hit(&page, Some(&para), &o, (25.0 + 60.0) * 2.0, 10.0), Hit::Tab(0));
        assert_eq!(hit(&page, Some(&para), &o, 50.0, 10.0), Hit::MarginLeft);
        assert_eq!(hit(&page, Some(&para), &o, 330.0, 10.0), Hit::Band);
        assert_eq!(hit(&page, Some(&para), &o, 20.0, 10.0), Hit::Nothing);
    }
}
