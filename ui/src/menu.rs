//! The context menu and the drop-down menu, as Euro-Office draws them (web-apps
//! `dropdown-menu.less`, `dropdown-submenu.less`): a panel of the normal background with a 1 px
//! line and 8 px corners, 5 px above and below the items; an item is 26 px tall (5 px above and
//! below a 16 px line) with 20 px at both sides and the normal 11 px text; the hover colour is
//! `--highlight-button-hover`; a menu with icons or check marks shifts every item right by the
//! icon column (24 px + 8 px) and puts the icon or the mark in it; a submenu row ends with a
//! small triangle; a divider is a 1 px line with 4 px above and below; a disabled item is drawn
//! at 40% opacity and presses nothing.
//!
//! The widget keeps no state. The view owns where the menu is, which submenu is open and what
//! a press does:
//!
//! ```text
//! // in the view's render, when the menu is open at (x, y)
//! let items = vec![
//!     ui::menu::Item::new("cut", "Cut").icon("cut").shortcut("Ctrl+X"),
//!     ui::menu::Item::new("paste", "Paste").disabled(),
//!     ui::menu::Item::separator(),
//!     ui::menu::Item::new("bold", "Bold").checked(self.bold),
//!     ui::menu::Item::new("more", "More").submenu(vec![ui::menu::Item::new("a", "A")]),
//! ];
//! div().absolute().left(px(x)).top(px(y)).child(ui::menu::menu(
//!     "ctx", &items, self.sub.as_deref(), &chrome, scale, cx,
//!     |v, id, window, cx| v.run(id, window, cx),       // a press on an item
//!     |v, sub, cx| v.sub = sub,                         // a submenu row was hovered or pressed
//! ))
//! ```
//!
//! [`height`] and [`width`] give the size the menu will have, so the view can keep it inside the
//! window before drawing.

use crate::glyph::{glyph, Glyph};
use crate::theme::Chrome;
use gpui::{div, prelude::*, px, Context, Div, ElementId, MouseButton, SharedString, Window};
use std::rc::Rc;

/// One row of a menu.
#[derive(Clone, Debug, Default)]
pub struct Item {
    /// What the view gets back when the row is pressed
    pub id: SharedString,
    pub label: SharedString,
    /// Icon name in the icon set (`icons/<name>.svg`)
    pub icon: Option<SharedString>,
    /// Shown at the right in the secondary colour
    pub shortcut: Option<SharedString>,
    pub checked: bool,
    pub enabled: bool,
    /// The rows of the submenu, if there is one
    pub sub: Vec<Item>,
    pub divider: bool,
}

impl Item {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Item {
        Item { id: id.into(), label: label.into(), enabled: true, ..Default::default() }
    }
    pub fn separator() -> Item {
        Item { divider: true, enabled: false, ..Default::default() }
    }
    pub fn icon(mut self, name: impl Into<SharedString>) -> Item {
        self.icon = Some(name.into());
        self
    }
    pub fn shortcut(mut self, s: impl Into<SharedString>) -> Item {
        self.shortcut = Some(s.into());
        self
    }
    pub fn checked(mut self, on: bool) -> Item {
        self.checked = on;
        self
    }
    pub fn disabled(mut self) -> Item {
        self.enabled = false;
        self
    }
    pub fn enabled(mut self, on: bool) -> Item {
        self.enabled = on;
        self
    }
    pub fn submenu(mut self, items: Vec<Item>) -> Item {
        self.sub = items;
        self
    }
}

/// Sizes in px at 100%.
pub mod size {
    pub const ITEM_H: f32 = 26.0;
    pub const PAD_X: f32 = 20.0;
    pub const PAD_Y: f32 = 5.0;
    pub const MIN_W: f32 = 160.0;
    /// The icon column that every item of a menu with icons or marks shifts by (24 + 8)
    pub const ICON_COL: f32 = 32.0;
    pub const ICON: f32 = 16.0;
    pub const DIVIDER_GAP: f32 = 4.0;
    pub const RADIUS: f32 = 8.0;
    pub const TEXT: f32 = 11.0;
}

fn shifted(items: &[Item]) -> bool {
    items.iter().any(|i| i.icon.is_some() || i.checked)
}

/// The height of a menu with these items, px.
pub fn height(items: &[Item], scale: f32) -> f32 {
    let rows: f32 = items
        .iter()
        .map(|i| if i.divider { 2.0 * size::DIVIDER_GAP + 1.0 } else { size::ITEM_H })
        .sum();
    scale * (rows + 2.0 * size::PAD_Y) + 2.0
}

/// The width of a menu with these items, px: the widest label plus the paddings, at least 160.
/// The width of text is estimated from the characters (a full-width character counts twice).
pub fn width(items: &[Item], scale: f32) -> f32 {
    let em = |s: &str| -> f32 { s.chars().map(|c| if c.is_ascii() { 0.55 } else { 1.0 }).sum::<f32>() * size::TEXT };
    let left = if shifted(items) { size::ICON_COL } else { size::PAD_X };
    let w = items
        .iter()
        .filter(|i| !i.divider)
        .map(|i| {
            let sc = i.shortcut.as_ref().map_or(0.0, |s| em(s) + 24.0);
            let sub = if i.sub.is_empty() { 0.0 } else { 12.0 };
            left + em(&i.label) + sc + sub + size::PAD_X
        })
        .fold(0.0, f32::max);
    scale * w.max(size::MIN_W) + 2.0
}

type OnPick<V> = Rc<dyn Fn(&mut V, &str, &mut Window, &mut Context<V>)>;
type OnSub<V> = Rc<dyn Fn(&mut V, Option<SharedString>, &mut Context<V>)>;

/// The menu. `open_sub` is the id of the row whose submenu is open. `on_pick` runs when an
/// enabled item without a submenu is pressed; `on_sub` is told which submenu row was hovered or
/// pressed (`Some(id)`), or that a plain row was hovered (`None`, so that the submenu closes).
/// `id` must be unique in the window.
pub fn menu<V: 'static>(
    id: impl Into<SharedString>,
    items: &[Item],
    open_sub: Option<&str>,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, &str, &mut Window, &mut Context<V>) + 'static,
    on_sub: impl Fn(&mut V, Option<SharedString>, &mut Context<V>) + 'static,
) -> Div {
    rows(&id.into(), items, open_sub, c, scale, cx, Rc::new(on_pick), Rc::new(on_sub))
}

#[allow(clippy::too_many_arguments)]
fn rows<V: 'static>(
    id: &SharedString,
    items: &[Item],
    open_sub: Option<&str>,
    c: &Chrome,
    s: f32,
    cx: &mut Context<V>,
    on_pick: OnPick<V>,
    on_sub: OnSub<V>,
) -> Div {
    let c = *c;
    let shift = shifted(items);
    let w = width(items, s);
    let mut col = div()
        .flex()
        .flex_col()
        .w(px(w))
        .py(px(s * size::PAD_Y))
        .rounded(px(s * size::RADIUS))
        .bg(c.toolbar)
        .border_1()
        .border_color(c.control_border)
        .shadow_md()
        // A press inside the menu does not reach what is behind it
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    for (n, it) in items.iter().enumerate() {
        if it.divider {
            col = col.child(div().h(px(1.0)).my(px(s * size::DIVIDER_GAP)).bg(c.divider));
            continue;
        }
        let (enabled, has_sub) = (it.enabled, !it.sub.is_empty());
        let rid = it.id.clone();
        let mut row = div()
            .id(ElementId::Name(format!("{id}-{n}").into()))
            .h(px(s * size::ITEM_H))
            .w_full()
            .flex_none()
            .pl(px(s * if shift { size::ICON_COL } else { size::PAD_X }))
            .pr(px(s * size::PAD_X))
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .text_size(px(s * size::TEXT))
            .text_color(c.text);
        if enabled {
            row = row.cursor_pointer().hover(move |x| x.bg(c.hover));
            if open_sub == Some(it.id.as_ref()) && has_sub {
                row = row.bg(c.hover);
            }
        } else {
            row = row.opacity(c.disabled_opacity);
        }
        // The icon column: the icon, or the check mark of an item that is on
        if shift {
            let col_w = s * 24.0;
            let mut cell = div().absolute().left(px(s * 4.0)).top(px(s * 1.0)).w(px(col_w)).h(px(col_w)).flex().items_center().justify_center();
            if it.checked {
                cell = cell.child(glyph(Glyph::Check, s * size::ICON, c.icon));
            } else if let Some(ic) = &it.icon {
                cell = cell.child(
                    gpui::svg()
                        .path(SharedString::from(format!("icons/{ic}.svg")))
                        .size(px(s * size::ICON))
                        .text_color(c.icon),
                );
            }
            row = row.child(cell);
        }
        row = row.child(div().flex_1().min_w(px(0.0)).whitespace_nowrap().overflow_hidden().child(it.label.clone()));
        if let Some(sc) = &it.shortcut {
            row = row.child(div().ml(px(s * 24.0)).text_color(c.text3).whitespace_nowrap().child(sc.clone()));
        }
        if has_sub {
            row = row.child(div().ml(px(s * 8.0)).child(glyph(Glyph::Right, s * 12.0, c.icon)));
        }
        let (pick, sub) = (on_pick.clone(), on_sub.clone());
        let (pid, sid) = (rid.clone(), rid.clone());
        row = row
            .on_hover(cx.listener({
                let sub = sub.clone();
                move |v, over: &bool, _, cx| {
                    if *over && enabled {
                        sub(v, if has_sub { Some(sid.clone()) } else { None }, cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, window, cx| {
                    cx.stop_propagation();
                    if !enabled {
                        return;
                    }
                    if has_sub {
                        sub(v, Some(pid.clone()), cx);
                    } else {
                        pick(v, &pid, window, cx);
                    }
                    cx.notify();
                }),
            );
        // A submenu opens beside its row, 1 px into it
        if has_sub && open_sub == Some(it.id.as_ref()) {
            let inner = rows(&SharedString::from(format!("{id}-{n}s")), &it.sub, None, &c, s, cx, on_pick.clone(), on_sub.clone());
            row = row.child(gpui::deferred(div().absolute().left(px(w - 1.0)).top(px(-s * (size::PAD_Y + 1.0))).child(inner)).with_priority(2));
        }
        col = col.child(row);
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_counts_items_dividers_and_padding() {
        let items = vec![Item::new("a", "A"), Item::separator(), Item::new("b", "B")];
        // 2 items of 26, a divider of 1 + 2 x 4, 2 x 5 padding, 2 px of line
        assert_eq!(height(&items, 1.0), 26.0 * 2.0 + 9.0 + 10.0 + 2.0);
        assert_eq!(height(&items, 2.0), 2.0 * (26.0 * 2.0 + 9.0 + 10.0) + 2.0);
    }

    #[test]
    fn width_is_at_least_160_and_grows_with_the_longest_row() {
        let short = vec![Item::new("a", "Cut")];
        assert_eq!(width(&short, 1.0), 162.0);
        let long = vec![Item::new("a", "A very long menu item label that needs room").shortcut("Ctrl+Shift+Alt+X")];
        assert!(width(&long, 1.0) > 162.0);
    }

    #[test]
    fn icons_and_marks_shift_the_items() {
        assert!(!shifted(&[Item::new("a", "A")]));
        assert!(shifted(&[Item::new("a", "A").icon("cut")]));
        assert!(shifted(&[Item::new("a", "A"), Item::new("b", "B").checked(true)]));
    }

    #[test]
    fn a_separator_presses_nothing_and_a_disabled_item_stays_disabled() {
        let s = Item::separator();
        assert!(s.divider && !s.enabled);
        assert!(!Item::new("a", "A").disabled().enabled);
        assert!(Item::new("a", "A").disabled().enabled(true).enabled);
    }
}
