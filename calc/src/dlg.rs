//! Euro-Office's dialog window, drawn in one place for the dialogs of the sheet.
//!
//! The shape is the one of `vendor/web-apps` (common/main/lib/component/Window.js and
//! the dialogs' less): a header with the title centred and a close mark at the right, a
//! thin line under it, a body with 15 px around it, and a footer with the primary button
//! (OK) and the plain one (Cancel) side by side. The colours come from `ui::theme`.
use gpui::prelude::*;
use gpui::{div, px, Div, SharedString, Stateful};
use ui::theme::Chrome;

/// The window with its header. Add the body, then [`footer`].
pub(crate) fn frame(ch: &Chrome, us: f32, width: f32, title: impl Into<SharedString>, close: Stateful<Div>) -> Div {
    div().w(px(us * width)).flex().flex_col()
        .bg(ch.toolbar).border_1().border_color(ch.border).rounded(px(8.0)).shadow_lg()
        .text_color(ch.text)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(div().h(px(us * 36.0)).px(px(us * 15.0)).flex().flex_row().items_center()
            .border_b_1().border_color(ch.divider)
            .child(div().w(px(us * 20.0)))
            .child(div().flex_1().flex().justify_center()
                .text_size(px(us * 12.0)).font_weight(gpui::FontWeight::BOLD)
                .whitespace_nowrap().overflow_hidden()
                .child(title.into()))
            .child(close
                .w(px(us * 20.0)).h(px(us * 20.0)).flex().items_center().justify_center()
                .rounded(px(3.0)).cursor_pointer().text_size(px(us * 13.0)).text_color(ch.icon)
                .hover(move |s| s.bg(ch.hover))
                .child("✕")))
}

/// The body: 15 px of room on every side and a gap between the lines.
pub(crate) fn body(us: f32) -> Div {
    div().p(px(us * 15.0)).flex().flex_col().gap(px(us * 8.0))
}

/// A field with a thin border; `focus` gives it the focus colour (a blue ring).
pub(crate) fn field(ch: &Chrome, us: f32, focus: bool) -> Div {
    div().h(px(us * 22.0)).px(px(us * 6.0)).flex().items_center()
        .bg(ch.toolbar).border_1()
        .border_color(if focus { ch.primary } else { ch.control_border })
        .rounded(px(2.0)).text_size(px(us * 12.0)).text_color(ch.text)
        .whitespace_nowrap().overflow_hidden()
}

/// The primary button: filled with the primary colour, white bold text.
pub(crate) fn primary(ch: &Chrome, us: f32, id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    let (bg, hov) = (ch.primary, ch.primary_hover);
    div().id(id).h(px(us * 22.0)).min_w(px(us * 86.0)).px(px(us * 12.0))
        .flex().items_center().justify_center().rounded(px(3.0))
        .bg(bg).text_color(gpui::white()).text_size(px(us * 12.0))
        .font_weight(gpui::FontWeight::BOLD)
        .cursor_pointer().hover(move |s| s.bg(hov))
        .child(label.into())
}

/// The plain button of the footer (Cancel and the like).
pub(crate) fn plain(ch: &Chrome, us: f32, id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    let hover = ch.hover;
    div().id(id).h(px(us * 22.0)).min_w(px(us * 86.0)).px(px(us * 12.0))
        .flex().items_center().justify_center().rounded(px(3.0))
        .bg(ch.toolbar).border_1().border_color(ch.control_border)
        .text_color(ch.text).text_size(px(us * 12.0)).font_weight(gpui::FontWeight::BOLD)
        .cursor_pointer().hover(move |s| s.bg(hover))
        .child(label.into())
}

/// The footer: the primary button, then the plain one, in the middle.
pub(crate) fn footer(us: f32, ok: Stateful<Div>, cancel: Stateful<Div>) -> Div {
    div().pb(px(us * 15.0)).px(px(us * 15.0)).flex().flex_row().justify_center().gap(px(us * 8.0))
        .child(ok).child(cancel)
}
