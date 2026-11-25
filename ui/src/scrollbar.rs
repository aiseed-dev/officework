//! The scroll bar of the editors, drawn as Euro-Office draws it (sdkjs common/scroll.js with
//! the colours of `--canvas-scroll-*`): a 14 px bar, a 13 px arrow button at each end, a thumb
//! with a 1 px line and grip lines in the middle (at least 34 px long), the pane colour as the
//! track, hover and pressed colours for the thumb and the buttons.
//!
//! The widget keeps no scroll position. The view owns the offset and passes it in every frame
//! (`Metrics`); the widget calls `on_scroll` with the new offset when the user presses an arrow,
//! clicks the track or drags the thumb. All numbers (`content`, `view`, `offset`, `step`) are in
//! one unit chosen by the view (pixels, lines, rows). The wheel stays with the view: see
//! [`wheel`] for the common conversion.
//!
//! ```text
//! // in the view's render, with `bar: Rc<ui::scrollbar::BarState>` kept in the view
//! ui::scrollbar::vbar("doc-vbar", &self.bar_v, ui::scrollbar::Metrics {
//!     content: total_height, view: viewport_height, offset: self.scroll_y, step: 40.0,
//! }, &chrome, scale, cx, |v, off, cx| v.scroll_y = off)
//! ```

use crate::theme::Chrome;
use gpui::{
    canvas, div, point, prelude::*, px, Bounds, Context, DispatchPhase, Div, ElementId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, ScrollDelta, ScrollWheelEvent,
    SharedString, Stateful,
};
use std::cell::Cell;
use std::rc::Rc;

/// Thickness of the bar and the side of an arrow button (px at 100%).
pub const THICKNESS: f32 = 14.0;
pub const BUTTON: f32 = 13.0;
/// The shortest thumb (`scrollerMinHeight`).
pub const MIN_THUMB: f32 = 34.0;

/// What the view tells the bar each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Size of everything that can be scrolled.
    pub content: f32,
    /// Size of the part that is visible.
    pub view: f32,
    /// Where the visible part starts (0 ..= content - view).
    pub offset: f32,
    /// What an arrow press moves (`vscrollStep` is 10 px in Euro-Office).
    pub step: f32,
}

impl Metrics {
    pub fn max_offset(&self) -> f32 {
        (self.content - self.view).max(0.0)
    }
    /// The bar is drawn only when something is hidden.
    pub fn scrolls(&self) -> bool {
        self.content > self.view + 0.5 && self.view > 0.0
    }
}

/// The thumb's start and length along a track of `track` px, with the shortest thumb `min`.
pub fn thumb(track: f32, m: Metrics, min: f32) -> (f32, f32) {
    if !m.scrolls() || track <= 0.0 {
        return (0.0, track.max(0.0));
    }
    let len = (track * m.view / m.content).max(min).min(track);
    let room = (track - len).max(0.0);
    let max = m.max_offset();
    let start = if max > 0.0 { room * (m.offset.clamp(0.0, max) / max) } else { 0.0 };
    (start, len)
}

/// The offset that puts the thumb's start at `start` px along the track.
pub fn offset_for(track: f32, m: Metrics, min: f32, start: f32) -> f32 {
    let (_, len) = thumb(track, m, min);
    let room = (track - len).max(0.0);
    if room <= 0.0 {
        return 0.0;
    }
    (start / room).clamp(0.0, 1.0) * m.max_offset()
}

/// What the bar remembers between frames; the view keeps one per bar (`Rc<BarState>`).
#[derive(Default)]
pub struct BarState {
    /// While the thumb is held: where the pointer is inside the thumb (px along the bar).
    grab: Cell<Option<f32>>,
    /// Start of the bar along its axis and the track length, from the last drawing (window px).
    origin: Cell<f32>,
    track: Cell<f32>,
}

impl BarState {
    pub fn new() -> Rc<BarState> {
        Rc::new(BarState::default())
    }
    /// Whether the thumb is held at the moment.
    pub fn dragging(&self) -> bool {
        self.grab.get().is_some()
    }
}

/// Lines and pixels the wheel moved, as `(dx, dy)` in `line_px` units of the view's choice:
/// a wheel notch counts `line_px` per line, a touch pad sends pixels. Positive `dy` means the
/// content moves up (scroll down). A platform that did not turn shift + wheel into a sideways
/// move gets that here.
pub fn wheel(e: &ScrollWheelEvent, line_px: f32) -> (f32, f32) {
    let (dx, dy) = match e.delta {
        ScrollDelta::Lines(l) => (-l.x * line_px, -l.y * line_px),
        ScrollDelta::Pixels(p) => (-f32::from(p.x), -f32::from(p.y)),
    };
    if e.modifiers.shift && dx == 0.0 {
        (dy, 0.0)
    } else {
        (dx, dy)
    }
}

/// Vertical bar. `id` must be unique in the window. The returned element is `THICKNESS * scale`
/// wide and as tall as its parent gives it; put it in a flex row beside the content or
/// position it absolutely at the right edge.
pub fn vbar<V: 'static>(
    id: impl Into<SharedString>,
    state: &Rc<BarState>,
    m: Metrics,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_scroll: impl Fn(&mut V, f32, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    bar(true, id.into(), state, m, c, scale, cx, Rc::new(on_scroll))
}

/// Horizontal bar, `THICKNESS * scale` tall.
pub fn hbar<V: 'static>(
    id: impl Into<SharedString>,
    state: &Rc<BarState>,
    m: Metrics,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_scroll: impl Fn(&mut V, f32, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    bar(false, id.into(), state, m, c, scale, cx, Rc::new(on_scroll))
}

type OnScroll<V> = Rc<dyn Fn(&mut V, f32, &mut Context<V>)>;

#[allow(clippy::too_many_arguments)]
fn bar<V: 'static>(
    vertical: bool,
    id: SharedString,
    state: &Rc<BarState>,
    m: Metrics,
    c: &Chrome,
    s: f32,
    cx: &mut Context<V>,
    on: OnScroll<V>,
) -> Stateful<Div> {
    let c = *c;
    let along = move |p: gpui::Point<gpui::Pixels>| if vertical { f32::from(p.y) } else { f32::from(p.x) };
    let track = state.track.get();
    let (start, len) = thumb(track, m, MIN_THUMB * s);

    let mut root = div().id(ElementId::Name(id.clone())).relative().flex().bg(c.canvas);
    root = if vertical {
        root.flex_col().w(px(s * THICKNESS)).h_full().flex_none()
    } else {
        root.flex_row().h(px(s * THICKNESS)).w_full().flex_none()
    };
    if !m.scrolls() {
        // Nothing hidden: the arrows are drawn dimmed and press nothing, like Euro-Office's
        // bars of a document that fits.
        return root
            .child(arrow(vertical, true, &c, s, &id, cx, None))
            .child(div().flex_1())
            .child(arrow(vertical, false, &c, s, &id, cx, None));
    }

    // Records where the bar is and, while the thumb is held, follows the pointer anywhere in
    // the window.
    let st = state.clone();
    let st2 = state.clone();
    let ent = cx.entity();
    let on2 = on.clone();
    let probe = canvas(
        move |b: Bounds<gpui::Pixels>, window, _| {
            let (o, l) = if vertical {
                (f32::from(b.origin.y), f32::from(b.size.height))
            } else {
                (f32::from(b.origin.x), f32::from(b.size.width))
            };
            let tr = (l - 2.0 * s * (BUTTON + 1.0)).max(0.0);
            st.origin.set(o + s * (BUTTON + 1.0));
            if (st.track.get() - tr).abs() > 0.5 {
                st.track.set(tr);
                // The thumb was placed from the old length: draw again with the new one
                window.on_next_frame(|w, _| w.refresh());
            }
        },
        move |_, _, window, _| {
            if st2.grab.get().is_none() {
                return;
            }
            let (st3, ent3, on3) = (st2.clone(), ent.clone(), on2.clone());
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(grab) = st3.grab.get() else { return };
                if e.pressed_button != Some(MouseButton::Left) {
                    st3.grab.set(None);
                    window.refresh();
                    return;
                }
                let at = along(e.position) - st3.origin.get() - grab;
                let off = offset_for(st3.track.get(), m, MIN_THUMB * s, at);
                ent3.update(cx, |v, cx| {
                    on3(v, off, cx);
                    cx.notify();
                });
            });
            let st4 = st2.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && st4.grab.take().is_some() {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .size_full();

    let held = state.grab.get().is_some();
    let (tb, tbd, tg) = (c.scroll_thumb, c.scroll_border, c.scroll_target);
    let (tbh, tbdh) = (c.scroll_thumb_hover, c.scroll_border_hover);
    let (tbp, tbdp, tgp) = (c.scroll_thumb_pressed, c.scroll_border_pressed, c.scroll_target_pressed);
    let (b, bd, g) = if held { (tbp, tbdp, tgp) } else { (tb, tbd, tg) };
    let mut th = div()
        .id(ElementId::Name(format!("{id}-thumb").into()))
        .absolute()
        .bg(b)
        .border_1()
        .border_color(bd)
        .flex()
        .items_center()
        .justify_center()
        .when(!held, |d| d.hover(move |x| x.bg(tbh).border_color(tbdh)))
        .active(move |x| x.bg(tbp).border_color(tbdp));
    th = if vertical {
        th.left(px(s)).w(px(s * BUTTON)).top(px(start)).h(px(len))
    } else {
        th.top(px(s)).h(px(s * BUTTON)).left(px(start)).w(px(len))
    };
    if len >= s * MIN_THUMB {
        // Grip: 7 lines of 5 px, 2 px apart (`img-scroll-y`)
        let col = g;
        let mut grip = div().flex().gap(px(s)).items_center().justify_center();
        grip = if vertical { grip.flex_col() } else { grip.flex_row() };
        for _ in 0..7 {
            let line = div().bg(col);
            grip = grip.child(if vertical { line.w(px(s * 5.0)).h(px(s)) } else { line.h(px(s * 5.0)).w(px(s)) });
        }
        th = th.child(grip);
    }
    let st_down = state.clone();
    let origin_of = state.clone();
    th = th.on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
        let pointer = along(e.position);
        let (start, _) = thumb(origin_of.track.get(), m, MIN_THUMB * s);
        st_down.grab.set(Some(pointer - origin_of.origin.get() - start));
        cx.stop_propagation();
        window.refresh();
    });

    // The track: a press beside the thumb moves a page toward the pointer
    let st5 = state.clone();
    let on5 = on.clone();
    let track_el = div()
        .id(ElementId::Name(format!("{id}-track").into()))
        .relative()
        .flex_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                let pos = along(e.position) - st5.origin.get();
                let (start, len) = thumb(st5.track.get(), m, MIN_THUMB * s);
                let page = (m.view - m.step).max(m.step);
                let off = if pos < start { m.offset - page } else if pos > start + len { m.offset + page } else { return };
                on5(v, off.clamp(0.0, m.max_offset()), cx);
                cx.notify();
            }),
        )
        .child(th);

    let (up_on, dn_on) = (on.clone(), on.clone());
    root.child(probe)
        .child(arrow(
            vertical,
            true,
            &c,
            s,
            &id,
            cx,
            Some(Rc::new(move |v: &mut V, cx: &mut Context<V>| {
                up_on(v, (m.offset - m.step).clamp(0.0, m.max_offset()), cx);
            })),
        ))
        .child(track_el)
        .child(arrow(
            vertical,
            false,
            &c,
            s,
            &id,
            cx,
            Some(Rc::new(move |v: &mut V, cx: &mut Context<V>| {
                dn_on(v, (m.offset + m.step).clamp(0.0, m.max_offset()), cx);
            })),
        ))
}

type Press<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;

/// An arrow button: 13 px square with a 1 px line and a small triangle.
fn arrow<V: 'static>(
    vertical: bool,
    first: bool,
    c: &Chrome,
    s: f32,
    id: &SharedString,
    cx: &mut Context<V>,
    press: Option<Press<V>>,
) -> Stateful<Div> {
    let c = *c;
    let live = press.is_some();
    let tri = canvas(
        |_, _, _| {},
        move |b: Bounds<gpui::Pixels>, _, window, _| {
            let hot = live && b.contains(&window.mouse_position());
            let col = if hot { c.scroll_arrow_hover } else { c.scroll_arrow };
            let (cxm, cym) = (f32::from(b.origin.x) + f32::from(b.size.width) / 2.0, f32::from(b.origin.y) + f32::from(b.size.height) / 2.0);
            let (a, h) = (s * 3.5, s * 2.0); // half the base, half the height
            let pts: [(f32, f32); 3] = match (vertical, first) {
                (true, true) => [(cxm, cym - h), (cxm - a, cym + h), (cxm + a, cym + h)],
                (true, false) => [(cxm, cym + h), (cxm - a, cym - h), (cxm + a, cym - h)],
                (false, true) => [(cxm - h, cym), (cxm + h, cym - a), (cxm + h, cym + a)],
                (false, false) => [(cxm + h, cym), (cxm - h, cym - a), (cxm - h, cym + a)],
            };
            let mut p = PathBuilder::fill();
            p.move_to(point(px(pts[0].0), px(pts[0].1)));
            p.line_to(point(px(pts[1].0), px(pts[1].1)));
            p.line_to(point(px(pts[2].0), px(pts[2].1)));
            p.close();
            if let Ok(path) = p.build() {
                window.paint_path(path, col);
            }
        },
    )
    .absolute()
    .size_full();
    let mut d = div()
        .id(ElementId::Name(format!("{id}-{}", if first { "a" } else { "b" }).into()))
        .relative()
        .flex_none()
        .w(px(s * BUTTON))
        .h(px(s * BUTTON))
        .border_1()
        .border_color(c.scroll_border)
        .bg(c.scroll_thumb)
        .child(tri);
    d = if vertical { d.ml(px(s)).when(first, |d| d.mb(px(s))).when(!first, |d| d.mt(px(s))) } else { d.mt(px(s)).when(first, |d| d.mr(px(s))).when(!first, |d| d.ml(px(s))) };
    if let Some(p) = press {
        let (bh, bdh, bp, bdp) = (c.scroll_thumb_hover, c.scroll_border_hover, c.scroll_thumb_pressed, c.scroll_border_pressed);
        d = d
            .hover(move |x| x.bg(bh).border_color(bdh))
            .active(move |x| x.bg(bp).border_color(bdp))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _: &MouseDownEvent, _, cx| {
                    p(v, cx);
                    cx.notify();
                }),
            );
    } else {
        d = d.opacity(c.disabled_opacity);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(content: f32, view: f32, offset: f32) -> Metrics {
        Metrics { content, view, offset, step: 10.0 }
    }

    #[test]
    fn the_thumb_is_the_visible_share_of_the_track() {
        let (s, l) = thumb(300.0, m(1000.0, 500.0, 0.0), 34.0);
        assert_eq!((s, l), (0.0, 150.0));
        let (s, l) = thumb(300.0, m(1000.0, 500.0, 500.0), 34.0);
        assert!((s - 150.0).abs() < 1e-3 && (l - 150.0).abs() < 1e-3);
    }

    #[test]
    fn the_thumb_is_never_shorter_than_the_minimum_and_stays_in_the_track() {
        let (s, l) = thumb(300.0, m(100000.0, 100.0, 99900.0), 34.0);
        assert_eq!(l, 34.0);
        assert!((s + l - 300.0).abs() < 1e-3);
    }

    #[test]
    fn dragging_the_thumb_maps_back_to_the_offset() {
        let mm = m(1000.0, 500.0, 123.0);
        let (s, _) = thumb(300.0, mm, 34.0);
        let back = offset_for(300.0, mm, 34.0, s);
        assert!((back - 123.0).abs() < 0.01);
        assert_eq!(offset_for(300.0, mm, 34.0, -50.0), 0.0);
        assert_eq!(offset_for(300.0, mm, 34.0, 1e6), 500.0);
    }

    #[test]
    fn a_document_that_fits_has_no_scrolling() {
        assert!(!m(100.0, 100.0, 0.0).scrolls());
        assert!(!m(50.0, 100.0, 0.0).scrolls());
        assert!(m(101.0, 100.0, 0.0).scrolls());
    }
}
