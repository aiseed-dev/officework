//! Euro-Office's Sort window (SortDialog.js): the levels of a sort, each with a column, what
//! to sort on and the order; New, Copy, Delete and the arrows work on the selected level.
//! The engine sorts by several columns (`Sheet::sort_by_columns`).

use crate::*;
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

/// The open Sort window.
pub(crate) struct SortDlg {
    /// Heading of every column of the table (its first row), or the column's letter
    pub(crate) heads: Vec<String>,
    /// The levels: column and whether ascending. The first is the strongest.
    pub(crate) levels: Vec<(u32, bool)>,
    /// The selected level
    pub(crate) sel: usize,
}

impl Calc {
    /// Opens the Sort window on the table (the sheet's used range, its first row being the
    /// headings, as `sort_by_columns` takes it).
    pub(crate) fn open_sort_dlg(&mut self) {
        let (rows, cols) = self.sheet().extent();
        if rows < 2 {
            self.status = ui::t!("no_table_sort_needs").into();
            return;
        }
        let heads: Vec<String> = (0..cols)
            .map(|c| {
                let h = self.sheet().get(Pos::new(0, c)).map(|x| x.value.display()).unwrap_or_default();
                if h.is_empty() { crate::col_name(c) } else { h }
            })
            .collect();
        let first = self.cursor.col.min(cols.saturating_sub(1));
        self.sort_dlg = Some(SortDlg { heads, levels: vec![(first, true)], sel: 0 });
    }

    /// OK: sorts by the levels, the heading row staying where it is.
    pub(crate) fn sort_dlg_ok(&mut self) {
        let Some(d) = self.sort_dlg.take() else { return };
        self.checkpoint();
        self.book.sheets[self.active].sort_by_columns(&d.levels, true);
        recalc_book(&mut self.book, self.active);
        self.dirty = true;
        self.sync_input();
        let names: Vec<String> = d
            .levels
            .iter()
            .map(|(c, asc)| {
                format!("{} {}", d.heads[*c as usize], if *asc { ui::t!("ascending") } else { ui::t!("descending") })
            })
            .collect();
        self.status = ui::tf!("sorted_header_row_kept", names.join(" → ")).into();
    }

    pub(crate) fn sort_dlg_view(
        &self,
        chrome: &ui::theme::Chrome,
        us: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let d = self.sort_dlg.as_ref()?;
        let chrome = *chrome;
        let close_x = div().id("sd-x").on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.sort_dlg = None;
            cx.notify();
        }));
        let ok = crate::dlg::primary(&chrome, us, "sd-ok", ui::t!("ok")).on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.sort_dlg_ok();
                cx.notify();
            }),
        );
        let cancel = crate::dlg::plain(&chrome, us, "sd-cancel", ui::t!("cancel")).on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.sort_dlg = None;
                cx.notify();
            }),
        );
        // One button of the row above the list; `act` works on the dialog
        let tool = |id: &'static str, label: &'static str, act: fn(&mut SortDlg), cx: &mut Context<Self>| {
            crate::dlg::plain(&chrome, us, id, label).min_w(px(us * 28.0)).h(px(us * 22.0))
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(d) = this.sort_dlg.as_mut() {
                        act(d);
                    }
                    cx.notify();
                }))
        };
        let tools = div().flex().flex_row().gap(px(us * 6.0))
            .child(tool("sd-new", ui::t!("sd_new"), |d| {
                let next = d.levels.last().map(|l| (l.0 + 1) % d.heads.len() as u32).unwrap_or(0);
                d.levels.push((next, true));
                d.sel = d.levels.len() - 1;
            }, cx))
            .child(tool("sd-copy", ui::t!("sd_copy"), |d| {
                let l = d.levels[d.sel];
                d.levels.insert(d.sel + 1, l);
                d.sel += 1;
            }, cx))
            .child(tool("sd-up", "▲", |d| {
                if d.sel > 0 {
                    d.levels.swap(d.sel, d.sel - 1);
                    d.sel -= 1;
                }
            }, cx))
            .child(tool("sd-down", "▼", |d| {
                if d.sel + 1 < d.levels.len() {
                    d.levels.swap(d.sel, d.sel + 1);
                    d.sel += 1;
                }
            }, cx))
            .child(div().flex_1())
            .child(tool("sd-del", ui::t!("sd_delete"), |d| {
                if d.levels.len() > 1 {
                    d.levels.remove(d.sel);
                    d.sel = d.sel.min(d.levels.len() - 1);
                }
            }, cx));
        let head = |t: &'static str, w: f32| {
            div().w(px(us * w)).text_size(px(us * 12.0)).text_color(chrome.text2).child(t)
        };
        let mut list = div().flex().flex_col().gap(px(us * 4.0)).p(px(us * 6.0))
            .border_1().border_color(chrome.control_border).rounded(px(2.0)).h(px(us * 173.0))
            .child(div().flex().flex_row().gap(px(us * 6.0))
                .child(head("", 70.0))
                .child(head(ui::t!("sd_column"), 150.0))
                .child(head(ui::t!("sd_sort_on"), 110.0))
                .child(head(ui::t!("sd_order"), 110.0)));
        for (i, (col, asc)) in d.levels.iter().enumerate() {
            let on = i == d.sel;
            let (col, asc) = (*col, *asc);
            let cell = |id: String, text: String, w: f32, act: Option<fn(&mut SortDlg, usize)>, cx: &mut Context<Self>| {
                let el = crate::dlg::field(&chrome, us, on).id(SharedString::from(id)).w(px(us * w)).cursor_pointer()
                    .child(SharedString::from(text));
                el.on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(d) = this.sort_dlg.as_mut() {
                        d.sel = i;
                        if let Some(f) = act {
                            f(d, i);
                        }
                    }
                    cx.notify();
                }))
            };
            list = list.child(
                div().flex().flex_row().gap(px(us * 6.0)).items_center()
                    .child(div().w(px(us * 70.0)).text_size(px(us * 12.0)).text_color(chrome.text)
                        .child(if i == 0 { ui::t!("sd_sort_by") } else { ui::t!("sd_then_by") }))
                    // A press on the column goes to the next column of the table
                    .child(cell(format!("sd-c{i}"), d.heads[col as usize].clone(), 150.0, Some(|d, i| {
                        d.levels[i].0 = (d.levels[i].0 + 1) % d.heads.len() as u32;
                    }), cx))
                    .child(cell(format!("sd-s{i}"), ui::t!("sd_values").to_string(), 110.0, None, cx))
                    .child(cell(format!("sd-o{i}"),
                        if asc { ui::t!("sd_az") } else { ui::t!("sd_za") }.to_string(), 110.0,
                        Some(|d, i| d.levels[i].1 = !d.levels[i].1), cx)),
            );
        }
        Some(
            div().absolute().inset_0().flex().items_center().justify_center()
                .child(crate::dlg::frame(&chrome, us, 480.0, ui::t!("sd_title"), close_x)
                    .child(crate::dlg::body(us)
                        .child(div().text_size(px(us * 12.0)).text_color(chrome.text).child(ui::t!("sd_levels")))
                        .child(tools)
                        .child(list))
                    .child(crate::dlg::footer(us, ok, cancel)))
                .into_any_element(),
        )
    }
}
