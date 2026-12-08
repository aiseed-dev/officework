//! The strips of icons at the left and the right edge of the editor, as Euro-Office draws them
//! (common.less `.tool-menu-btns`, buttons.less `.btn-category`): 44 px wide on the pane colour,
//! the buttons 28 x 24 px with a 24 px icon, 10 px apart, the first one 15 px below the ribbon card's padding.
//! A button is highlighted while its panel is open; a button that does not apply to the
//! selection is dimmed.

use crate::theme::Chrome;
use gpui::prelude::*;
use gpui::{div, px, Div, SharedString, Stateful};

/// Width of a strip including its edge line
pub const W: f32 = 44.0;

struct Tip(SharedString, f32);

impl gpui::Render for Tip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        crate::theme::tooltip(self.0.clone(), self.1)
    }
}

/// One button of a strip. `on` is the pressed look, `enabled` false dims it and removes the
/// hover.
pub fn button(id: &str, icon: &str, tip: &str, on: bool, enabled: bool, c: &Chrome, s: f32) -> Stateful<Div> {
    let tip = SharedString::from(tip.to_string());
    let (hover, pressed) = (c.hover, c.pressed);
    div()
        .id(SharedString::from(id.to_string()))
        .flex_none()
        .w(px(s * 28.0))
        .h(px(s * 24.0))
        .rounded(px(s * 4.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(if on { pressed } else { gpui::transparent_black().into() })
        .when(enabled, move |d| d.cursor_pointer().hover(move |h| h.bg(if on { c.pressed_hover } else { hover })))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), s)).into())
        .tooltip_show_delay(std::time::Duration::from_millis(150))
        .child(
            gpui::svg()
                .path(SharedString::from(format!("icons/{icon}.svg")))
                .size(px(s * 24.0))
                .text_color(c.icon)
                .opacity(if enabled { 1.0 } else { c.disabled_opacity }),
        )
}

/// The strip itself; `right` puts the edge line on the left side. Add the buttons with `.child`.
pub fn strip(right: bool, c: &Chrome, s: f32) -> Div {
    div()
        .flex_none()
        .w(px(s * W))
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(s * 10.0))
        .pt(px(s * 19.0))
        .bg(c.pane)
        .when(right, |d| d.border_l_1().border_color(c.border))
}
