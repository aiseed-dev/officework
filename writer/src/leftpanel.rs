//! The left panel of the document as Euro-Office draws it (LeftMenu.js, SearchPanel.js,
//! Navigation.js, Comments.js): a strip of icons at the left edge (find, comments, headings, and
//! the agent as ours), and beside it the panel with its title and a close button. The search tab
//! is the search panel itself: the two fields, the number of results with the previous and next
//! buttons, Replace and Replace All, the two options and the list of the places found.

use crate::rpanel::Look;
use crate::*;

impl Writer {
    /// Opens the tab `tab` of the left panel (0 headings, 1 comments, 2 find, 3 agent). The keys of
    /// the keyboard go to the find field while the search tab is open
    pub(crate) fn lp_select(&mut self, tab: u8) {
        self.rp_commit();
        self.nav_open = true;
        self.nav_tab = tab;
        if tab == 2 {
            self.find_open = true;
            self.find_field = 0;
            self.switch_target(Target::Body);
        } else {
            self.find_open = false;
        }
    }

    /// The frame: the strip of icons outside, then the card with the title and the close button
    pub(crate) fn lp_frame(&self, cx: &mut Context<Self>, look: &Look, title: &str, body: gpui::AnyElement) -> gpui::Div {
        let (c, us) = (look.c, look.us);
        let tab = self.nav_tab;
        let rail = div().flex_none().w(px(us * 34.0)).h_full().flex().flex_col().items_center().gap(px(us * 4.0)).py(px(us * 4.0))
            .child(self.rail_button(look, "nf-find", "replace", ui::t!("lp_find").to_string(), tab == 2, true)
                .on_click(cx.listener(|t, _, _, cx| { t.lp_select(2); cx.notify() })))
            .child(self.rail_button(look, "nf-cmt", "co-showcomment", ui::t!("lp_comments").to_string(), tab == 1, true)
                .on_click(cx.listener(|t, _, _, cx| { t.lp_select(1); cx.notify() })))
            .child(self.rail_button(look, "nf-head", "contents", ui::t!("lp_headings").to_string(), tab == 0, true)
                .on_click(cx.listener(|t, _, _, cx| { t.lp_select(0); cx.notify() })))
            // Ours only: the agent
            .child(self.rail_button(look, "nf-ai", "ai-ask", ui::t!("ai").to_string(), tab == 3, true)
                .on_click(cx.listener(|t, _, _, cx| { t.lp_select(3); cx.notify() })));
        let head = div().flex_none().h(px(us * 34.0)).flex().flex_row().items_center().justify_between().px(px(us * 10.0))
            .child(div().text_size(px(us * 12.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.text).child(SharedString::from(title.to_string())))
            .child(div().id("lp-close").w(px(us * 22.0)).h(px(us * 22.0)).flex().items_center().justify_center().rounded(px(us * 3.0))
                .text_size(px(us * 13.0)).text_color(c.text2).cursor_pointer().hover(move |s| s.bg(c.hover))
                .child("\u{2715}")
                .on_click(cx.listener(|t, _, _, cx| {
                    t.nav_open = false;
                    t.find_open = false;
                    cx.notify()
                })));
        div().flex_none().w(px(us * 250.0 + 34.0 * us)).h_full().flex().flex_row().bg(c.pane).py(px(us * 4.0)).pl(px(us * 2.0))
            .child(rail)
            .child(div().flex_1().min_w(px(0.0)).h_full().flex().flex_col().rounded(px(us * ui::theme::size::RADIUS_TOOLBAR)).bg(c.toolbar)
                .child(head)
                .child(div().id("lp-card").flex_1().min_h(px(0.0)).overflow_y_scroll().px(px(us * 10.0)).pb(px(us * 10.0)).child(body)))
    }

    /// A field of the search panel: the text of the editor with its caret, or the hint
    fn lp_field(&self, cx: &mut Context<Self>, look: &Look, which: usize, hint: &str) -> gpui::Stateful<gpui::Div> {
        let (c, us) = (look.c, look.us);
        let (ed, active) = if which == 0 { (&self.find_ed, self.find_field == 0) } else { (&self.repl_ed, self.find_field == 1) };
        let mut text = ed.text().to_string();
        let empty = text.is_empty();
        if active {
            let at = ed.cursor().min(text.len());
            text.insert(at, '|');
        }
        div().id(SharedString::from(format!("lp-field-{which}"))).w_full().h(px(us * 22.0)).px(px(us * 6.0)).flex().items_center()
            .border_1().rounded(px(2.0)).bg(c.toolbar).border_color(if active { c.primary } else { c.control_border })
            .text_size(px(us * 11.0)).text_color(if empty && !active { c.text3 } else { c.text }).overflow_hidden().whitespace_nowrap().cursor_text()
            .child(SharedString::from(if empty && !active { hint.to_string() } else { text }))
            .on_click(cx.listener(move |t, _, _, cx| {
                t.find_field = which;
                cx.notify()
            }))
    }

    /// The body of the search tab
    pub(crate) fn lp_find_body(&self, cx: &mut Context<Self>, look: &Look) -> gpui::Div {
        let (c, us) = (look.c, look.us);
        let term = self.find_ed.text().to_string();
        let text = self.ed.text().to_string();
        let all = if term.is_empty() { Vec::new() } else { crate::search::find_all(&text, &term, self.find_case, self.find_whole) };
        let sel = self.ed.selection();
        let now = all.iter().position(|(s, e)| *s == sel.start && *e == sel.end);
        let mut b = div().flex().flex_col().gap(px(us * 8.0));
        b = b.child(self.lp_field(cx, look, 0, ui::t!("lp_find")));
        b = b.child(self.lp_field(cx, look, 1, ui::t!("lp_replace_with")));
        let label = if term.is_empty() {
            String::new()
        } else if all.is_empty() {
            ui::t!("lp_no_matches").to_string()
        } else {
            ui::tf!("lp_results", now.map(|i| i + 1).unwrap_or(0), all.len()).to_string()
        };
        let nav = |id: &'static str, glyph: &'static str, tip: &'static str, cx: &mut Context<Self>| {
            div().id(id).w(px(us * 22.0)).h(px(us * 22.0)).flex().items_center().justify_center().rounded(px(us * 3.0)).cursor_pointer()
                .text_size(px(us * 9.0)).text_color(c.text2).hover(move |s| s.bg(c.hover)).child(glyph)
                .tooltip(move |_, cx| cx.new(|_| crate::view::Tip(tip.into(), us)).into())
                .on_click(cx.listener(move |t, _, _, cx| {
                    if id == "lp-prev" { t.find_prev() } else { t.find_next() }
                    cx.notify()
                }))
        };
        b = b.child(div().flex().flex_row().items_center().justify_between()
            .child(div().text_size(px(us * 11.0)).text_color(c.text2).child(SharedString::from(label)))
            .child(div().flex().flex_row().child(nav("lp-prev", "\u{25B2}", ui::t!("lp_prev"), cx)).child(nav("lp-next", "\u{25BC}", ui::t!("lp_next"), cx))));
        let btn = |id: &'static str, label: &str, cx: &mut Context<Self>| {
            div().id(id).h(px(us * 22.0)).px(px(us * 10.0)).flex().items_center().justify_center().border_1().border_color(c.control_border)
                .rounded(px(2.0)).text_size(px(us * 11.0)).text_color(c.text).cursor_pointer().hover(move |s| s.bg(c.hover))
                .child(SharedString::from(label.to_string()))
                .on_click(cx.listener(move |t, _, _, cx| {
                    if id == "lp-replace" { t.replace_current() } else { t.replace_all() }
                    cx.notify()
                }))
        };
        b = b.child(div().flex().flex_row().gap(px(us * 6.0))
            .child(btn("lp-replace", ui::t!("rp_replace_one"), cx))
            .child(btn("lp-replace-all", ui::t!("lp_replace_all"), cx)));
        let check = |id: &'static str, label: &str, on: bool, cx: &mut Context<Self>| {
            div().id(id).flex().flex_row().items_center().gap(px(us * 6.0)).cursor_pointer()
                .child(div().flex_none().w(px(us * 14.0)).h(px(us * 14.0)).rounded(px(2.0)).border_1()
                    .border_color(if on { c.primary } else { c.control_border }).bg(if on { c.primary } else { c.toolbar })
                    .flex().items_center().justify_center().text_size(px(us * 10.0)).text_color(gpui::white())
                    .child(if on { "\u{2713}" } else { "" }))
                .child(div().text_size(px(us * 11.0)).text_color(c.text).child(SharedString::from(label.to_string())))
                .on_click(cx.listener(move |t, _, _, cx| {
                    if id == "lp-case" { t.find_case = !t.find_case } else { t.find_whole = !t.find_whole }
                    cx.notify()
                }))
        };
        b = b.child(check("lp-case", ui::t!("lp_case"), self.find_case, cx));
        b = b.child(check("lp-whole", ui::t!("lp_whole"), self.find_whole, cx));
        // Ours: where to search (this document, this file, a folder)
        let scope = |id: &'static str, label: &str, on: bool, cx: &mut Context<Self>| {
            div().id(id).h(px(us * 20.0)).px(px(us * 8.0)).flex().items_center().rounded(px(us * 3.0)).border_1()
                .border_color(if on { c.primary } else { c.control_border }).bg(if on { c.pressed } else { c.toolbar })
                .text_size(px(us * 10.5)).text_color(c.text).cursor_pointer().hover(move |s| s.bg(c.hover))
                .child(SharedString::from(label.to_string()))
                .on_click(cx.listener(move |t, _, _, cx| {
                    match id {
                        "lp-s-doc" => t.find_file = false,
                        "lp-s-file" => t.find_file = true,
                        _ => {
                            // The whole folder is searched from the page of the file
                            t.tab = 0;
                            t.file_view = 2;
                        }
                    }
                    cx.notify()
                }))
        };
        b = b.child(div().flex().flex_row().items_center().gap(px(us * 4.0)).flex_wrap()
            .child(div().text_size(px(us * 10.5)).text_color(c.text2).child(ui::t!("search")))
            .child(scope("lp-s-doc", ui::t!("document_5"), !self.find_file, cx))
            .child(scope("lp-s-file", ui::t!("file_2"), self.find_file, cx))
            .child(scope("lp-s-dir", ui::t!("folder_3"), false, cx)));
        // The places found, as lines of the text; a press goes there
        let mut list = div().flex().flex_col().mt(px(us * 4.0));
        for (i, (s, _)) in all.iter().take(60).enumerate() {
            let b0 = *s;
            let s0 = text[..b0].rfind('\n').map(|x| x + 1).unwrap_or(0);
            let e0 = text[b0..].find('\n').map(|x| b0 + x).unwrap_or(text.len());
            let line: String = text[s0..e0].chars().take(40).collect();
            list = list.child(div().id(SharedString::from(format!("navf-{i}"))).min_h(px(us * 24.0)).px(px(us * 6.0)).flex().items_center().rounded(px(us * 3.0))
                .text_size(px(us * 11.0)).text_color(c.text).cursor_pointer().whitespace_nowrap().overflow_hidden()
                .bg(if now == Some(i) { c.pressed } else { gpui::transparent_black().into() })
                .hover(move |s| s.bg(c.hover))
                .child(SharedString::from(line))
                .on_click(cx.listener(move |t, _, _, cx| {
                    t.switch_target(Target::Body);
                    t.ed.move_to(b0, false);
                    t.follow_caret();
                    cx.notify()
                })));
        }
        b.child(list)
    }
}
