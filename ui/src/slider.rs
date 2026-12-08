//! A slider as Euro-Office draws it in the right panel (`slider.less`): a 4 px track that is
//! blue up to the thumb and grey after it, and a 12 px round thumb. The widget keeps no state:
//! the track is cut into `STEPS` strips, and a press or a drag over a strip calls `on_set` with
//! the value of that strip (0 to `STEPS`).

use crate::theme::Chrome;
use gpui::{div, prelude::*, px, Context, Div, ElementId, MouseButton, MouseMoveEvent, SharedString};

/// Number of values besides 0.
pub const STEPS: usize = 100;
/// Width of the track in px at scale 1.
pub const WIDTH: f32 = 80.0;
const THUMB: f32 = 12.0;

/// `value` is 0..=100. `on_set(view, value, cx)` is called while the pointer is pressed on the
/// track.
pub fn slider<V: 'static>(
    id: impl Into<SharedString>,
    value: usize,
    enabled: bool,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_set: impl Fn(&mut V, usize, &mut Context<V>) + Clone + 'static,
) -> Div {
    let (c, s) = (*c, scale);
    let id: SharedString = id.into();
    let value = value.min(STEPS);
    let w = s * WIDTH;
    let usable = w - s * THUMB;
    let x = usable * value as f32 / STEPS as f32;
    let mut strips = div().absolute().left(px(0.0)).top(px(0.0)).w(px(w)).h(px(s * 16.0)).flex().flex_row();
    for i in 0..=STEPS {
        let (down, drag) = (on_set.clone(), on_set.clone());
        strips = strips.child(
            div()
                .id(ElementId::Name(format!("{id}-{i}").into()))
                .h_full()
                .w(px(if i == 0 || i == STEPS { w / STEPS as f32 / 2.0 } else { w / STEPS as f32 }))
                .when(enabled, |d| d.cursor_pointer())
                .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                    if enabled {
                        cx.stop_propagation();
                        down(v, i, cx);
                        cx.notify();
                    }
                }))
                .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                    if enabled && e.pressed_button == Some(MouseButton::Left) {
                        drag(v, i, cx);
                        cx.notify();
                    }
                })),
        );
    }
    let d = div()
        .relative()
        .w(px(w))
        .h(px(s * 16.0))
        .flex_none()
        .child(div().absolute().left(px(s * THUMB / 2.0)).top(px(s * 6.5)).w(px(usable)).h(px(s * 3.0)).rounded(px(s * 1.5)).bg(c.control_border))
        .child(div().absolute().left(px(s * THUMB / 2.0)).top(px(s * 6.5)).w(px(x)).h(px(s * 3.0)).rounded(px(s * 1.5)).bg(c.primary))
        .child(div().absolute().left(px(x - s)).top(px(s * 1.0)).w(px(s * (THUMB + 2.0))).h(px(s * (THUMB + 2.0))).rounded(px(s * (THUMB + 2.0) / 2.0)).bg(c.primary).border_2().border_color(c.toolbar).shadow_sm())
        .child(strips);
    if enabled { d } else { d.opacity(c.disabled_opacity) }
}
