//! Ribbon widgets in Euro-Office's measures, for the editors to call instead of their hand-built
//! buttons (the ribbon's own table stays in `face`; this is only how things are drawn):
//!
//! * [`large_button`]: icon 28 px over a caption that wraps onto two lines at a fixed width;
//! * [`small_button`]: 24 px high, icon and an optional caption, the 12 px text;
//! * [`check_box`]: a 16 px box with the label (the View tab's check boxes);
//! * [`gallery`]: the styles gallery (writer paragraph styles, calc cell styles) with the
//!   expand arrow and the drop panel;
//! * [`card`]: the row of groups that collapses into the "more" button and its drop panel when
//!   the window is too narrow, so that no group is clipped (Mixtbar.js `resizeToolbar`);
//! * [`group_gap`]: the thin line between groups with Euro-Office's spacing;
//! * the widths of the combo boxes: [`FONT_NAME_W`], [`FONT_SIZE_W`], [`NUMBER_FORMAT_W`],
//!   [`ZOOM_W`] for `ui::controls::combo`.
//!
//! Hover and pressed are two shades everywhere (`Chrome::hover`, `Chrome::pressed`). Nothing
//! here keeps state; the view owns what is on, what is open and what a press does.

use crate::glyph::{glyph, Glyph};
use crate::theme::Chrome;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, ElementId, MouseButton, Rgba, SharedString, Stateful};
use std::rc::Rc;

/// The ribbon's text size (px at 100%).
pub const TEXT: f32 = 12.0;
/// Euro-Office's combo box widths in the ribbon (measured at 1600 px).
pub const FONT_NAME_W: f32 = 128.0;
pub const FONT_SIZE_W: f32 = 44.0;
pub const NUMBER_FORMAT_W: f32 = 154.0;
pub const ZOOM_W: f32 = 64.0;
/// Height of a small button, the gap between two rows of them, and the height of a group
/// (`--x-small-btn-size`, `--toolbar-small-btn-margin-top`, `--toolbar-group-height`).
pub const SMALL_H: f32 = 24.0;
/// The arrow cell of a button with a drop-down
pub const ARROW_W: f32 = 16.0;
/// The size of an icon in a small button: Euro-Office's v2 icons are drawn on a 24 px grid.
pub const ICON: f32 = 24.0;
pub const ROW_GAP: f32 = 12.0;
pub const GROUP_H: f32 = SMALL_H * 2.0 + ROW_GAP;
/// Space left of a group and at each side of a group line (`.group`, `.separator`).
pub const GROUP_PAD: f32 = 10.0;
/// The gap between two buttons of a row. Euro-Office's buttons stand 28 px apart (24 px and a
/// 4 px margin), measured on a live window; groups are 10 px from their divider.
pub const BTN_GAP: f32 = 4.0;

/// A rough width of `text` at the ribbon's size: a full-width character is one em, any other
/// 0.55 em.
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars().map(|c| if c.is_ascii() { 0.55 } else { 1.0 }).sum::<f32>() * size
}

/// The width of a large button for `label`: the caption stays on one line, between 35 and
/// 160 px (`.x-huge .caption { max-width: 160px; white-space: pre }`, `min-width: 35px`).
pub fn large_width(label: &str, scale: f32) -> f32 {
    if compact_next() {
        return scale * COMPACT_W;
    }
    scale * (text_width(label, TEXT) + 8.0).clamp(35.0, 160.0)
}

/// The width of a large button without its caption (`.x-huge { min-width: 35px }`).
pub const COMPACT_W: f32 = 35.0;

thread_local! {
    /// (first compact large button, large buttons asked for so far, the next one is compact)
    static COMPACT: std::cell::Cell<(usize, usize, bool)> = const { std::cell::Cell::new((usize::MAX, 0, false)) };
}

/// Starts a pass over the ribbon's large buttons: those from the `from`-th on (counted by the
/// calls of [`large_width`]) lose their captions, as Euro-Office's `compactwidth` class does.
pub fn compact_begin(from: usize) {
    COMPACT.with(|c| c.set((from, 0, false)));
}

/// Ends the pass: every large button has its caption again.
pub fn compact_end() {
    compact_begin(usize::MAX);
}

/// Starts counting the large buttons again from the first one, keeping `from`.
pub fn compact_restart() {
    COMPACT.with(|c| c.set((c.get().0, 0, false)));
}

/// How many large buttons the pass has seen.
pub fn compact_count() -> usize {
    COMPACT.with(|c| c.get().1)
}

/// Counts one large button; tells whether it is compact (and remembers that for the
/// [`large_button`] that follows).
fn compact_next() -> bool {
    COMPACT.with(|c| {
        let (from, n, _) = c.get();
        let compact = n >= from;
        c.set((from, n + 1, compact));
        compact
    })
}

/// Whether the large button being built right now is compact.
fn compact_take() -> bool {
    COMPACT.with(|c| {
        let (from, n, on) = c.get();
        c.set((from, n, false));
        on
    })
}

/// Builds the groups of a ribbon tab as Euro-Office lays them out when the window is narrow:
/// first with every caption; if they are wider than `available`, the large buttons lose their
/// captions one by one from the right until the row fits (or all of them have), and only then
/// does [`card`] move groups to the more panel. `build` makes the groups and must call
/// [`large_width`] for each large button it creates, in the same order every time.
pub fn build_fitting(available: f32, mut build: impl FnMut() -> Vec<Group>) -> Vec<Group> {
    compact_begin(usize::MAX);
    let mut groups = build();
    let n = compact_count();
    let wide = |g: &[Group]| g.iter().map(|g| g.width).sum::<f32>() > available + 0.5;
    let mut k = n;
    while wide(&groups) && k > 0 {
        k -= 1;
        compact_begin(k);
        groups = build();
    }
    compact_end();
    groups
}

/// The width of a small button as [`small_button`] lays it out: a 24 px square for an icon
/// alone, 4 px padding around icon and arrow when it only has a drop-down arrow, and 6 px
/// padding around icon, caption and arrow (4 px apart) when it has a caption. The caption's
/// width is [`text_width`]'s estimate; everything else is exact.
pub fn small_width(icon: bool, label: Option<&str>, menu: bool, scale: f32) -> f32 {
    let arrow = if menu { 8.0 } else { 0.0 };
    let w = match label {
        Some(l) => {
            let parts = 1 + icon as u32 + menu as u32;
            12.0 + if icon { ICON } else { 0.0 } + text_width(l, TEXT) + arrow + 4.0 * (parts - 1) as f32
        }
        // Euro-Office: the icon cell (24 px) and the arrow cell (16 px)
        None if menu && icon => SMALL_H + ARROW_W,
        None if menu => 8.0 + arrow,
        None => SMALL_H,
    };
    scale * w
}

/// How a button looks: pressed while the thing is on, dimmed when it cannot be used.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub on: bool,
    pub disabled: bool,
}

type OnPress<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;

fn shade(d: Stateful<Div>, st: State, c: &Chrome) -> Stateful<Div> {
    let (h, p, ph) = (c.hover, c.pressed, c.pressed_hover);
    if st.disabled {
        return d.opacity(c.disabled_opacity);
    }
    let d = d.cursor_pointer().hover(move |x| x.bg(if st.on { ph } else { h })).active(move |x| x.bg(p));
    if st.on { d.bg(c.pressed) } else { d }
}

/// A large button: `icon` (name in the icon set) 28 px over the caption. The caption wraps onto
/// two lines at `width` px, centred; `menu` adds the drop-down arrow after it. A compact button
/// (see [`compact_begin`]) shows no caption, only the icon and the arrow. `width` is in
/// logical px already scaled; [`large_width`] gives a good one.
#[allow(clippy::too_many_arguments)]
pub fn large_button<V: 'static>(
    id: impl Into<SharedString>,
    icon: &str,
    label: &str,
    menu: bool,
    st: State,
    width: f32,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_press: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let (c, s) = (*c, scale);
    let compact = compact_take();
    let on: OnPress<V> = Rc::new(on_press);
    let d = div()
        .id(ElementId::Name(id.into()))
        .w(px(width))
        .h(px(s * GROUP_H))
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(s * 4.0))
        .rounded(px(3.0))
        .text_size(px(s * TEXT))
        .line_height(px(s * 14.0))
        .text_color(c.text)
        .child(crate::icon(icon, s * 28.0, &c))
        .child(
            div()
                .mt(px(s * 4.0))
                .w_full()
                .px(px(s * 2.0))
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .when(!compact, |d| d.child(SharedString::from(label.to_string())))
                .when(menu, |d| d.child(glyph(Glyph::Down, s * 8.0, c.icon))),
        );
    let d = shade(d, st, &c);
    if st.disabled {
        d
    } else {
        d.on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
            on(v, cx);
            cx.notify();
        }))
    }
}

/// A small button, 24 px high: a 24 px square when it has only an icon, wider when it has a
/// caption (icon 16 px, then the 12 px text).
#[allow(clippy::too_many_arguments)]
pub fn small_button<V: 'static>(
    id: impl Into<SharedString>,
    icon: Option<&str>,
    label: Option<&str>,
    menu: bool,
    st: State,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_press: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let (c, s) = (*c, scale);
    let on: OnPress<V> = Rc::new(on_press);
    let mut d = div()
        .id(ElementId::Name(id.into()))
        .h(px(s * SMALL_H))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(s * 4.0))
        .rounded(px(3.0))
        .text_size(px(s * TEXT))
        .text_color(c.text);
    let cells = menu && label.is_none() && icon.is_some();
    d = if label.is_some() { d.px(px(s * 6.0)) } else if cells { d.w(px(s * (SMALL_H + ARROW_W))).gap(px(0.0)) } else if menu { d.px(px(s * 4.0)) } else { d.w(px(s * SMALL_H)) };
    if let Some(i) = icon {
        d = d.child(if cells {
            div().w(px(s * SMALL_H)).flex().items_center().justify_center().child(crate::icon(i, s * ICON, &c))
        } else {
            div().child(crate::icon(i, s * ICON, &c))
        });
    }
    if let Some(l) = label {
        d = d.child(div().whitespace_nowrap().child(SharedString::from(l.to_string())));
    }
    if menu {
        d = d.child(if cells {
            div().w(px(s * ARROW_W)).flex().items_center().justify_center().child(glyph(Glyph::Down, s * 8.0, c.icon))
        } else {
            div().child(glyph(Glyph::Down, s * 8.0, c.icon))
        });
    }
    let d = shade(d, st, &c);
    if st.disabled {
        d
    } else {
        d.on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
            on(v, cx);
            cx.notify();
        }))
    }
}

/// A split button, 24 px high: the icon (24 px wide) does the main action, the arrow (16 px
/// wide) opens the drop-down. Each part is shaded on its own.
#[allow(clippy::too_many_arguments)]
pub fn split_button<V: 'static>(
    id: impl Into<SharedString>,
    icon: &str,
    st: State,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_main: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_arrow: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    split_button_bar(id, icon, None, st, c, scale, cx, on_main, on_arrow)
}

/// A split button with a bar of the current colour under the icon (Euro-Office's font colour
/// and fill colour buttons: a 20 x 3 px bar on the lower edge of the icon cell).
#[allow(clippy::too_many_arguments)]
pub fn split_button_bar<V: 'static>(
    id: impl Into<SharedString>,
    icon: &str,
    bar: Option<gpui::Rgba>,
    st: State,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_main: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_arrow: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let (c, s) = (*c, scale);
    let id: SharedString = id.into();
    let (main, arrow): (OnPress<V>, OnPress<V>) = (Rc::new(on_main), Rc::new(on_arrow));
    let part = |suffix: &str, w: f32| {
        div()
            .id(ElementId::Name(format!("{id}-{suffix}").into()))
            .w(px(s * w))
            .h(px(s * SMALL_H))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.0))
    };
    let m = shade(
        part("main", SMALL_H)
            .relative()
            .child(crate::icon(icon, s * ICON, &c))
            .children(bar.map(|b| div().absolute().left(px(s * 2.0)).bottom(px(s * 1.0)).w(px(s * 20.0)).h(px(s * 3.0)).bg(b))),
        st,
        &c,
    );
    let a = shade(part("arrow", ARROW_W).child(glyph(Glyph::Down, s * 8.0, c.icon)), State { on: false, ..st }, &c);
    let (m, a) = if st.disabled {
        (m, a)
    } else {
        (
            m.on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                main(v, cx);
                cx.notify();
            })),
            a.on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                arrow(v, cx);
                cx.notify();
            })),
        )
    };
    div().id(ElementId::Name(id.clone())).flex().flex_row().flex_none().child(m).child(a)
}

/// A check box with its label: a 16 px box with a 1 px line and 2 px corners, filled with the
/// primary colour and a white check mark when on.
#[allow(clippy::too_many_arguments)]
pub fn check_box<V: 'static>(
    id: impl Into<SharedString>,
    label: &str,
    checked: bool,
    disabled: bool,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_toggle: impl Fn(&mut V, bool, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let (c, s) = (*c, scale);
    // The box is the shared one drawn as Euro-Office's white theme
    let bx = crate::controls::check_box(checked, true, &c, s);
    let d = div()
        .id(ElementId::Name(id.into()))
        .h(px(s * SMALL_H))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(s * 8.0))
        .text_size(px(s * TEXT))
        .text_color(c.text)
        .child(bx)
        .child(div().whitespace_nowrap().child(SharedString::from(label.to_string())));
    if disabled {
        d.opacity(c.disabled_opacity)
    } else {
        d.cursor_pointer().on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
            on_toggle(v, !checked, cx);
            cx.notify();
        }))
    }
}

/// The thin line between two groups: 1 px, `GROUP_PAD` px at each side, as tall as a group.
pub fn group_gap(c: &Chrome, scale: f32) -> Div {
    div().w(px(1.0)).h(px(scale * GROUP_H)).mx(px(scale * GROUP_PAD)).flex_none().bg(c.divider)
}

/// One entry of the styles gallery. `bg`, `fg`, `size` and `bold` draw the sample of the style
/// (the cell's fill and text colour for the sheet, the paragraph's text for the document).
#[derive(Clone, Debug)]
pub struct Sample {
    pub id: SharedString,
    pub label: SharedString,
    pub bg: Option<Rgba>,
    pub fg: Rgba,
    pub size: f32,
    pub bold: bool,
    pub border: Option<Rgba>,
}

/// The parts of a sample that [`Sample`] does not carry: the style's own font, italic and
/// underline, so that a paragraph style's thumbnail looks like the style.
#[derive(Clone, Debug, Default)]
pub struct SampleLook {
    pub italic: bool,
    pub underline: bool,
    pub font: Option<SharedString>,
}

/// The gallery's measures: `cols` x `rows` samples in the row, each `item_w` x `item_h` px,
/// 2 px apart, and the expand arrow at the right (Euro-Office: 3 x 2 samples of 105 x 22 for the
/// cell styles, 3 x 1 of 84 x 48 for the paragraph styles).
#[derive(Clone, Copy, Debug)]
pub struct GalleryShape {
    pub cols: usize,
    pub rows: usize,
    pub item_w: f32,
    pub item_h: f32,
    /// Columns of the drop panel
    pub panel_cols: usize,
    /// Draw a sample as the style's thumbnail (Euro-Office's `_drawStyle`): the text at the
    /// style's size, left aligned 13 px from the tile's edge, baseline at 33 px from its top
    pub thumb: bool,
}

impl GalleryShape {
    pub const CELL_STYLES: GalleryShape = GalleryShape { cols: 3, rows: 2, item_w: 105.0, item_h: 22.0, panel_cols: 4, thumb: false };
    pub const PARAGRAPH_STYLES: GalleryShape = GalleryShape { cols: 3, rows: 1, item_w: 108.0, item_h: 46.0, panel_cols: 3, thumb: true };
}

fn sample_el<V: 'static>(
    id: &SharedString,
    it: &Sample,
    look: &SampleLook,
    selected: bool,
    shape: &GalleryShape,
    c: &Chrome,
    s: f32,
    cx: &mut Context<V>,
    on: Rc<dyn Fn(&mut V, &str, &mut Context<V>)>,
) -> Stateful<Div> {
    let c = *c;
    let pick = it.id.clone();
    let hover_border = c.control_border;
    let label = if shape.thumb {
        // The thumbnail: the text keeps the style's own size, so a big style is cut by the tile
        let line = s * it.size * 1.25;
        div()
            .absolute()
            .left(px(s * 13.0))
            .top(px(s * 33.0 - line * 0.78))
            .h(px(line))
            .line_height(px(line))
            .whitespace_nowrap()
            .child(it.label.clone())
    } else {
        div().whitespace_nowrap().overflow_hidden().child(it.label.clone())
    };
    div()
        .id(ElementId::Name(format!("{id}-{}", it.id).into()))
        .w(px(s * shape.item_w))
        .h(px(s * shape.item_h))
        .flex_none()
        .flex()
        .items_center()
        .relative()
        .when(!shape.thumb, |d| d.px(px(s * 6.0)))
        .overflow_hidden()
        .bg(it.bg.unwrap_or(c.toolbar))
        .text_color(it.fg)
        .text_size(px(s * it.size))
        .when(it.bold, |d| d.font_weight(gpui::FontWeight::BOLD))
        .when(look.italic, |d| d.italic())
        .when(look.underline, |d| d.underline())
        .when_some(look.font.clone(), |d, f| d.font_family(f))
        .border_1()
        .border_color(if selected { c.primary } else { it.border.unwrap_or(c.control_border) })
        .when(selected, |d| d.border_2())
        .cursor_pointer()
        .hover(move |x| x.border_color(hover_border))
        .child(label)
        .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
            cx.stop_propagation();
            on(v, &pick, cx);
            cx.notify();
        }))
}

/// The gallery: the first `cols * rows` samples in a grid, the expand arrow at the right, and,
/// when `expanded`, a drop panel under it with all samples. `on_pick` gets the sample's id;
/// `on_expand` is told whether the panel should be open.
#[allow(clippy::too_many_arguments)]
pub fn gallery<V: 'static>(
    id: impl Into<SharedString>,
    items: &[Sample],
    selected: Option<&str>,
    shape: GalleryShape,
    expanded: bool,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
    on_expand: impl Fn(&mut V, bool, &mut Context<V>) + 'static,
) -> Div {
    gallery_looks(id, items, &[], selected, shape, expanded, c, scale, cx, on_pick, on_expand)
}

/// [`gallery`] with the font, italic and underline of each sample (`looks[i]` belongs to
/// `items[i]`; a missing one means the plain look).
#[allow(clippy::too_many_arguments)]
pub fn gallery_looks<V: 'static>(
    id: impl Into<SharedString>,
    items: &[Sample],
    looks: &[SampleLook],
    selected: Option<&str>,
    shape: GalleryShape,
    expanded: bool,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
    on_expand: impl Fn(&mut V, bool, &mut Context<V>) + 'static,
) -> Div {
    let plain = SampleLook::default();
    let (c, s) = (*c, scale);
    let id: SharedString = id.into();
    let on: Rc<dyn Fn(&mut V, &str, &mut Context<V>)> = Rc::new(on_pick);
    let shown = shape.cols * shape.rows;
    let mut grid = div().flex().flex_col().gap(px(s * 2.0));
    for r in 0..shape.rows {
        let mut row = div().flex().flex_row().gap(px(s * 2.0));
        for (k, it) in items.iter().enumerate().skip(r * shape.cols).take(shape.cols) {
            row = row.child(sample_el(&id, it, looks.get(k).unwrap_or(&plain), selected == Some(it.id.as_ref()), &shape, &c, s, cx, on.clone()));
        }
        grid = grid.child(row);
    }
    let _ = shown;
    let h = s * (shape.item_h * shape.rows as f32 + 2.0 * (shape.rows as f32 - 1.0));
    let arrow = div()
        .id(ElementId::Name(format!("{id}-more").into()))
        .w(px(s * 16.0))
        .h(px(h))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(c.control_border)
        .cursor_pointer()
        .hover(move |x| x.bg(c.hover))
        .active(move |x| x.bg(c.pressed))
        .child(glyph(Glyph::Down, s * 10.0, c.icon))
        .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
            cx.stop_propagation();
            on_expand(v, !expanded, cx);
            cx.notify();
        }));
    let mut out = div().relative().flex().flex_row().gap(px(s * 2.0)).child(grid).child(arrow);
    if expanded {
        let mut panel = div()
            .absolute()
            .top(px(h + s * 4.0))
            .left(px(0.0))
            .p(px(s * 6.0))
            .flex()
            .flex_col()
            .gap(px(s * 2.0))
            .rounded(px(s * 8.0))
            .bg(c.toolbar)
            .border_1()
            .border_color(c.control_border)
            .shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (ci, chunk) in items.chunks(shape.panel_cols.max(1)).enumerate() {
            let mut row = div().flex().flex_row().gap(px(s * 2.0));
            for (j, it) in chunk.iter().enumerate() {
                let k = ci * shape.panel_cols.max(1) + j;
                row = row.child(sample_el(&id, it, looks.get(k).unwrap_or(&plain), selected == Some(it.id.as_ref()), &shape, &c, s, cx, on.clone()));
            }
            panel = panel.child(row);
        }
        out = out.child(gpui::deferred(panel).with_priority(2));
    }
    out
}

/// Which groups stay in the card and which go to the more panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Split {
    /// The first `visible` groups stay in the row
    pub visible: usize,
    /// Whether the more button is needed
    pub more: bool,
}

/// The width of the more button with its padding (`.more-box`: 12 px and 6 px, a 28 px icon).
pub const MORE_W: f32 = 46.0;

/// How many of the groups (with the widths in `widths`, each including its gap) fit in
/// `available` px. When they all fit there is no more button; otherwise the button's width is
/// kept free and the groups that do not fit go to the panel.
pub fn split(widths: &[f32], available: f32) -> Split {
    let total: f32 = widths.iter().sum();
    if total <= available {
        return Split { visible: widths.len(), more: false };
    }
    let room = available - MORE_W;
    let (mut used, mut n) = (0.0, 0);
    for w in widths {
        if used + w > room {
            break;
        }
        used += w;
        n += 1;
    }
    Split { visible: n, more: true }
}

/// A group for [`card`]: the finished element and its width in px (buttons plus the gap before
/// the next group).
pub struct Group {
    pub el: AnyElement,
    pub width: f32,
}

/// The ribbon card's content: the groups in a row, and, when they are wider than `available`
/// px, the more button at the right end with the rest of the groups in a drop panel under the
/// card while `more_open`. Every group is either in the row or in the panel, never clipped.
/// The panel wraps its groups onto several rows if they are wider than the window.
pub fn card<V: 'static>(
    id: impl Into<SharedString>,
    groups: Vec<Group>,
    available: f32,
    more_open: bool,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_more: impl Fn(&mut V, bool, &mut Context<V>) + 'static,
) -> Div {
    card_with_low(id, groups, &[], available, more_open, c, scale, cx, on_more)
}

/// [`card`] where the groups at the indexes `low` give way first: when the row is too wide they
/// go to the panel (last of them first) before any other group does, so that the group Euro-Office
/// keeps longest (the styles gallery) stays in the row.
#[allow(clippy::too_many_arguments)]
pub fn card_with_low<V: 'static>(
    id: impl Into<SharedString>,
    groups: Vec<Group>,
    low: &[usize],
    available: f32,
    more_open: bool,
    c: &Chrome,
    scale: f32,
    cx: &mut Context<V>,
    on_more: impl Fn(&mut V, bool, &mut Context<V>) + 'static,
) -> Div {
    let (c, s) = (*c, scale);
    let id: SharedString = id.into();
    // The groups that stay in the row, in order; the others wait for the panel
    let mut keep: Vec<bool> = vec![true; groups.len()];
    let total: f32 = groups.iter().map(|g| g.width).sum();
    let mut used = total;
    if total > available {
        for &i in low.iter().rev() {
            if used + MORE_W <= available {
                break;
            }
            if i < keep.len() && keep[i] {
                keep[i] = false;
                used -= groups[i].width;
            }
        }
    }
    let kept_idx: Vec<usize> = (0..groups.len()).filter(|&i| keep[i]).collect();
    let widths: Vec<f32> = kept_idx.iter().map(|&i| groups[i].width).collect();
    let any_low_out = keep.iter().any(|k| !k);
    let mut sp = split(&widths, available - if any_low_out { MORE_W } else { 0.0 });
    if any_low_out {
        sp.more = true;
    }
    let mut row = div().relative().flex().flex_row().items_center().h(px(s * GROUP_H)).w_full();
    let mut rest = Vec::new();
    let mut pos = 0usize;
    for (i, g) in groups.into_iter().enumerate() {
        if !keep[i] {
            rest.push(g.el);
        } else {
            if pos < sp.visible {
                row = row.child(g.el);
            } else {
                rest.push(g.el);
            }
            pos += 1;
        }
    }
    if sp.more {
        row = row.child(div().flex_1());
        row = row.child(
            div()
                .id(ElementId::Name(format!("{id}-more").into()))
                .w(px(s * MORE_W))
                .h(px(s * GROUP_H))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(s * 4.0))
                .text_size(px(s * TEXT))
                .line_height(px(s * 14.0))
                .text_color(c.text)
                .rounded(px(3.0))
                .cursor_pointer()
                .when(more_open, |d| d.bg(c.pressed))
                .hover(move |x| x.bg(c.hover))
                .active(move |x| x.bg(c.pressed))
                .child(
                    // Euro-Office's "more" icon: three dots in the 28 px icon cell, caption below
                    div().h(px(s * 28.0)).flex().flex_row().items_center().gap(px(s * 3.0)).children((0..3).map(|_| div().w(px(s * 3.0)).h(px(s * 3.0)).rounded_full().bg(c.icon))),
                )
                .child(div().mt(px(s * 4.0)).child(SharedString::from(crate::t!("ribbon_more"))))
                .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    on_more(v, !more_open, cx);
                    cx.notify();
                })),
        );
        if more_open {
            row = row.child(gpui::deferred(
                div()
                    .absolute()
                    .top(px(s * (GROUP_H + 12.0)))
                    .right(px(0.0))
                    .max_w(px(available.max(200.0)))
                    .p(px(s * 8.0))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(s * 8.0))
                    .rounded(px(s * 8.0))
                    .bg(c.toolbar)
                    .border_1()
                    .border_color(c.control_border)
                    .shadow_md()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(rest),
            ).with_priority(2));
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_buttons_are_counted_and_lose_their_caption_width() {
        compact_begin(1);
        assert!(large_width("Paste special", 1.0) > COMPACT_W);
        assert_eq!(large_width("Paste special", 1.0), COMPACT_W);
        assert_eq!(compact_count(), 2);
        compact_end();
        assert!(large_width("Paste special", 1.0) > COMPACT_W);
    }

    #[test]
    fn everything_fits_without_the_more_button() {
        assert_eq!(split(&[100.0, 120.0, 80.0], 400.0), Split { visible: 3, more: false });
    }

    #[test]
    fn groups_that_do_not_fit_go_to_the_more_panel_and_the_button_keeps_its_room() {
        let w = [100.0, 120.0, 80.0, 90.0];
        let sp = split(&w, 330.0);
        assert!(sp.more);
        let used: f32 = w[..sp.visible].iter().sum();
        assert!(used + MORE_W <= 330.0, "the visible groups and the button fit");
        assert_eq!(sp.visible, 2);
    }

    #[test]
    fn a_group_wider_than_the_card_is_not_clipped_it_moves_to_the_panel() {
        let sp = split(&[500.0, 100.0], 300.0);
        assert_eq!(sp, Split { visible: 0, more: true });
    }

    #[test]
    fn large_captions_stay_on_one_line_between_35_and_160() {
        assert_eq!(large_width("Cut", 1.0), 35.0);
        let w = large_width("データの入力規則", 1.0);
        assert!((100.0..=160.0).contains(&w));
        assert!(large_width("Paste special options and more of it", 2.0) <= 320.0);
    }
}
