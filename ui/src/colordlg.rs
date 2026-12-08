//! The colour picker of Euro-Office's "More colors" window (`ExtendedColorDialog.js`,
//! `HSBColorPicker.js`, `extended-color-picker.less`): a square for saturation (to the right) and
//! brightness (upwards), a bar for the hue at its right with an arrow at each side, and the
//! two stacked fields "New" and "Current" under the caption.
//!
//! The widgets keep no colour of their own. The window owns the colour as [`Hsb`] and the
//! text fields (R, G, B, #); it gets a new [`Hsb`] from [`picker`] when the user presses or
//! drags in the square or on the bar.
//!
//! ```text
//! ui::colordlg::picker("cd", &state, hsb, &chrome, scale, cx, |v, hsb, cx| v.hsb = hsb)
//! ```

use crate::theme::Chrome;
use gpui::{
    canvas, div, linear_color_stop, linear_gradient, prelude::*, px, Bounds, Context, DispatchPhase,
    Div, ElementId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels,
    Rgba, SharedString,
};
use std::cell::Cell;
use std::rc::Rc;

/// Width of the window (px), `Common.UI.ExtendedColorDialog`.
pub const WIDTH: f32 = 356.0;
/// The square of saturation and brightness (`.cnt-hb`).
pub const AREA_W: f32 = 195.0;
pub const AREA_H: f32 = 196.0;
/// The hue bar (`.cnt-sat`) and the space before it (`.cnt-root` margin).
pub const HUE_W: f32 = 12.0;
pub const HUE_GAP: f32 = 16.0;

/// A colour as hue (0 to 360), saturation and brightness (0 to 100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsb {
    pub h: f32,
    pub s: f32,
    pub b: f32,
}

impl Hsb {
    /// From red, green and blue (0 to 255). `keep_hue` is used for greys, which have no hue.
    pub fn from_rgb(r: u8, g: u8, b: u8, keep_hue: f32) -> Hsb {
        let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d < 1e-6 {
            keep_hue
        } else if max == r {
            60.0 * (((g - b) / d).rem_euclid(6.0))
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        let s = if max <= 0.0 { 0.0 } else { d / max * 100.0 };
        Hsb { h, s, b: max * 100.0 }
    }

    /// Red, green and blue, rounded.
    pub fn to_rgb(self) -> (u8, u8, u8) {
        let (s, v) = (self.s / 100.0, self.b / 100.0);
        let h = self.h.rem_euclid(360.0) / 60.0;
        let i = h.floor();
        let f = h - i;
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        let (r, g, b) = match i as i32 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        let u = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
        (u(r), u(g), u(b))
    }

    /// `RRGGBB` in capitals.
    pub fn hex(self) -> String {
        let (r, g, b) = self.to_rgb();
        format!("{r:02X}{g:02X}{b:02X}")
    }

    /// From `RRGGBB` (with or without `#`); `None` when the text is not a colour.
    pub fn from_hex(t: &str, keep_hue: f32) -> Option<Hsb> {
        let t = t.trim().trim_start_matches('#');
        if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(t, 16).ok()?;
        Some(Hsb::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8, keep_hue))
    }
}

/// The colour of `RRGGBB` for drawing.
pub fn rgba(hex: &str) -> Rgba {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    Rgba { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 }
}

/// What the picker remembers between frames (one per window, `Rc`).
#[derive(Default)]
pub struct PickerState {
    /// Where the square and the bar were drawn last (window px)
    area: Cell<Option<Bounds<Pixels>>>,
    bar: Cell<Option<Bounds<Pixels>>>,
    /// 0 nothing held, 1 the square, 2 the bar
    held: Cell<u8>,
}

impl PickerState {
    pub fn new() -> Rc<PickerState> {
        Rc::new(PickerState::default())
    }
}

/// Where a point lies in `b`, as fractions of its width and height, kept inside 0..1.
fn fraction(b: &Bounds<Pixels>, p: gpui::Point<Pixels>) -> (f32, f32) {
    let w = f32::from(b.size.width).max(1.0);
    let h = f32::from(b.size.height).max(1.0);
    (
        ((f32::from(p.x) - f32::from(b.origin.x)) / w).clamp(0.0, 1.0),
        ((f32::from(p.y) - f32::from(b.origin.y)) / h).clamp(0.0, 1.0),
    )
}

type OnChange<V> = Rc<dyn Fn(&mut V, Hsb, &mut Context<V>)>;

/// The result of a press or a drag at `p`: the new colour.
fn apply(held: u8, st: &PickerState, hsb: Hsb, p: gpui::Point<Pixels>) -> Option<Hsb> {
    match held {
        1 => {
            let (fx, fy) = fraction(&st.area.get()?, p);
            Some(Hsb { h: hsb.h, s: (fx * 100.0).round(), b: ((1.0 - fy) * 100.0).round() })
        }
        2 => {
            let (_, fy) = fraction(&st.bar.get()?, p);
            Some(Hsb { h: (fy * 360.0).floor().min(359.0), s: hsb.s, b: hsb.b })
        }
        _ => None,
    }
}

/// The square and the bar. `hsb` is the colour of the window.
#[allow(clippy::too_many_arguments)]
pub fn picker<V: 'static>(
    id: &str,
    state: &Rc<PickerState>,
    hsb: Hsb,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_change: impl Fn(&mut V, Hsb, &mut Context<V>) + 'static,
) -> Div {
    let s = scale;
    let _ = c;
    let on: OnChange<V> = Rc::new(on_change);
    let ent = cx.entity();

    // A canvas that records the bounds and, while the mouse is held, follows it anywhere in the window
    let probe = |which: u8, st: Rc<PickerState>, on: OnChange<V>, ent: gpui::Entity<V>| {
        canvas(
            {
                let st = st.clone();
                move |b: Bounds<Pixels>, _, _| {
                    if which == 1 {
                        st.area.set(Some(b));
                    } else {
                        st.bar.set(Some(b));
                    }
                }
            },
            move |_, _, window, _| {
                if st.held.get() != which {
                    return;
                }
                let (st2, on2, ent2) = (st.clone(), on.clone(), ent.clone());
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || st2.held.get() != which {
                        return;
                    }
                    if e.pressed_button != Some(MouseButton::Left) {
                        st2.held.set(0);
                        window.refresh();
                        return;
                    }
                    let p = e.position;
                    let st3 = st2.clone();
                    let on3 = on2.clone();
                    ent2.update(cx, |v, cx| {
                        if let Some(n) = apply(which, &st3, hsb, p) {
                            on3(v, n, cx);
                            cx.notify();
                        }
                    });
                });
                let st4 = st.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                    if phase == DispatchPhase::Capture && st4.held.replace(0) != 0 {
                        window.refresh();
                    }
                });
            },
        )
        .absolute()
        .size_full()
    };

    let hue_colour = Hsb { h: hsb.h, s: 100.0, b: 100.0 }.hex();
    let cur = rgba(&hsb.hex());
    let transparent = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let (aw, ah) = (s * AREA_W, s * AREA_H);

    // The square: white to the full colour from left to right, then clear to black downwards
    let press = |which: u8, st: Rc<PickerState>, on: OnChange<V>, ent: gpui::Entity<V>| {
        move |e: &MouseDownEvent, window: &mut gpui::Window, cx: &mut gpui::App| {
            cx.stop_propagation();
            st.held.set(which);
            let p = e.position;
            let (st2, on2) = (st.clone(), on.clone());
            ent.update(cx, |v, cx| {
                if let Some(n) = apply(which, &st2, hsb, p) {
                    on2(v, n, cx);
                }
                cx.notify();
            });
            window.refresh();
        }
    };
    let marker = |size: f32| {
        // A ring of black and white filled with the colour (`.cnt-hb-arrow`)
        div().absolute().w(px(s * size)).h(px(s * size)).rounded_full().border_1().border_color(black)
            .child(div().size_full().rounded_full().border_1().border_color(white).bg(cur))
    };
    let area = div()
        .id(ElementId::Name(format!("{id}-sb").into()))
        .relative()
        .flex_none()
        .w(px(aw))
        .h(px(ah))
        .cursor_pointer()
        .bg(linear_gradient(90.0, linear_color_stop(white, 0.0), linear_color_stop(rgba(&hue_colour), 1.0)))
        .child(
            div().absolute().size_full().bg(linear_gradient(
                180.0,
                linear_color_stop(transparent, 0.0),
                linear_color_stop(black, 1.0),
            )),
        )
        .child(
            marker(14.0)
                .left(px(s * (hsb.s / 100.0 * AREA_W - 7.0)))
                .top(px(s * ((1.0 - hsb.b / 100.0) * AREA_H - 7.0))),
        )
        .child(probe(1, state.clone(), on.clone(), ent.clone()))
        .on_mouse_down(MouseButton::Left, press(1, state.clone(), on.clone(), ent.clone()));

    // The bar: red, yellow, green, cyan, blue, magenta, red from top to bottom
    const STOPS: [&str; 7] = ["FF0000", "FFFF00", "00FF00", "00FFFF", "0000FF", "FF00FF", "FF0000"];
    let mut bar = div().id(ElementId::Name(format!("{id}-hue").into())).relative().flex_none().w(px(s * HUE_W)).h(px(ah)).flex().flex_col();
    for i in 0..6 {
        bar = bar.child(div().flex_1().w_full().bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(STOPS[i]), 0.0),
            linear_color_stop(rgba(STOPS[i + 1]), 1.0),
        )));
    }
    let y = (hsb.h / 360.0 * AREA_H).clamp(0.0, AREA_H);
    let arrow = |left: bool| {
        // A white triangle with a black edge that points at the bar (`.cnt-sat-arrow`)
        canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, _| {
                let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                let tri = |inset: f32, col: Rgba, window: &mut gpui::Window| {
                    let (xa, xb) = if left { (x0 + inset, x0 + w - inset) } else { (x0 + w - inset, x0 + inset) };
                    let mut p = PathBuilder::fill();
                    p.move_to(gpui::point(px(xa), px(y0 + inset)));
                    p.line_to(gpui::point(px(xb), px(y0 + h / 2.0)));
                    p.line_to(gpui::point(px(xa), px(y0 + h - inset)));
                    p.close();
                    if let Ok(path) = p.build() {
                        window.paint_path(path, col);
                    }
                };
                tri(0.0, black, window);
                tri(1.5, white, window);
            },
        )
        .absolute()
        .w(px(s * 6.0))
        .h(px(s * 12.0))
        .top(px(s * (y - 6.0)))
        .when(left, |d| d.left(px(s * -6.0)))
        .when(!left, |d| d.left(px(s * HUE_W)))
    };
    let bar = bar
        .child(arrow(true))
        .child(arrow(false))
        .child(probe(2, state.clone(), on.clone(), ent.clone()))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, press(2, state.clone(), on.clone(), ent.clone()));

    div().flex().flex_row().items_start().child(area).child(div().w(px(s * HUE_GAP))).child(bar)
}

/// The two blocks under the caption "New" and over "Current" (`.color-field-wrapper`): the
/// new colour above, the one that was before below. 63 px wide, 20 px high each, in a 1 px
/// frame with a 1 px space.
pub fn preview(new_hex: &str, current_hex: Option<&str>, c: &Chrome, scale: f32) -> Div {
    let s = scale;
    let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    div()
        .flex()
        .flex_col()
        .p(px(s))
        .rounded(px(2.0))
        .border_1()
        .border_color(c.control_border)
        .child(div().w(px(s * 63.0)).h(px(s * 20.0)).bg(rgba(new_hex)))
        .child(div().w(px(s * 63.0)).h(px(s * 20.0)).bg(current_hex.map(rgba).unwrap_or(white)))
}

/// A caption centred over a block of the dialog.
pub fn caption(text: impl Into<SharedString>, c: &Chrome, scale: f32) -> Div {
    div().w_full().h(px(scale * 16.0)).flex().items_center().justify_center().text_size(px(scale * 12.0)).text_color(c.text).child(text.into())
}

#[cfg(test)]
mod tests {
    use super::Hsb;

    #[test]
    fn rgb_and_hsb_agree() {
        for (r, g, b) in [(255u8, 0u8, 0u8), (0, 128, 255), (12, 200, 99), (255, 255, 255), (0, 0, 0)] {
            let h = Hsb::from_rgb(r, g, b, 0.0);
            let (r2, g2, b2) = h.to_rgb();
            assert_eq!((r, g, b), (r2, g2, b2), "{h:?}");
        }
        assert_eq!(Hsb { h: 0.0, s: 100.0, b: 100.0 }.hex(), "FF0000");
        assert_eq!(Hsb::from_hex("#00b050", 0.0).unwrap().hex(), "00B050");
        assert!(Hsb::from_hex("12345", 0.0).is_none());
        // A grey keeps the hue it had
        assert_eq!(Hsb::from_rgb(128, 128, 128, 210.0).h, 210.0);
    }
}
