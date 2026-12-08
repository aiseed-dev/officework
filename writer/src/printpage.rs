//! File > Print as Euro-Office draws it (PrintWithPreview.js): the column of settings, and the
//! preview of the page with the buttons to go to the next and the previous one. Our printing is the
//! PDF: the printer is "Print to PDF", the range is all pages, and the paper, the orientation and
//! the margins are those of the document (shown, not changed here). "Print using the system dialog"
//! writes the PDF to a temporary file and opens it with the machine's viewer, which has the dialog.
//! The preview draws the text of the page as the layout places it (no pictures or rules).

use crate::rpanel::Look;
use crate::*;

/// The name of a paper size from its width and height in mm (either way round)
fn paper_name(w: f32, h: f32) -> Option<&'static str> {
    let (a, b) = if w <= h { (w, h) } else { (h, w) };
    [
        ("A3", 297.0, 420.0),
        ("A4", 210.0, 297.0),
        ("A5", 148.0, 210.0),
        ("B4", 257.0, 364.0),
        ("B5", 182.0, 257.0),
        ("Letter", 215.9, 279.4),
        ("Legal", 215.9, 355.6),
    ]
    .iter()
    .find(|(_, pw, ph)| (a - pw).abs() < 1.5 && (b - ph).abs() < 1.5)
    .map(|(n, _, _)| *n)
}

impl Writer {
    /// The page the preview shows (0 based), kept inside the pages there are
    fn preview_page(&self) -> usize {
        self.print_page.min(self.page_offsets.len().saturating_sub(1))
    }

    /// Writes the PDF to a temporary file and opens it with the machine's viewer
    pub(crate) fn print_system(&mut self) {
        let path = std::env::temp_dir().join("officework-print.pdf");
        self.write_pdf(&path);
        self.status = match ui::open_outside(&path.display().to_string()) {
            ui::Opened::Yes => ui::tf!("opening_application_system_chose", "PDF").into(),
            ui::Opened::JustNow => ui::t!("just_opened").into(),
            ui::Opened::Failed => ui::tf!("no_application_associated_file", path.display().to_string()).into(),
        };
    }

    /// Prints the selected paragraphs ("Print selection"): the PDF of a copy of the document that
    /// holds only the paragraphs the selection touches, opened with the machine's viewer
    pub(crate) fn print_selection(&mut self) {
        self.flush_target();
        let sel = self.ed.selection();
        let text = self.ed.text().to_string();
        let end = sel.end.min(text.len());
        let first = text[..sel.start.min(end)].matches('\n').count();
        let last = text[..end].matches('\n').count();
        let mut copy = self.doc.clone();
        let mut at = 0usize;
        copy.blocks.retain(|b| match b {
            kumihan::Block::Para(_) => {
                at += 1;
                at - 1 >= first && at - 1 <= last
            }
            kumihan::Block::Table(_) => false,
        });
        let path = std::env::temp_dir().join("officework-print-selection.pdf");
        let made = paper::doc_pages(&copy, None).and_then(|mut pages| {
            paper::pdfw::put_ink(&mut pages.leaves, &copy.ink, pages.paper.height_mm);
            let fonts: Vec<&[u8]> = pages.fonts.iter().map(|(_, b)| b.as_slice()).collect();
            kumihan::atomic::save(&path, |f| {
                paper::pdfw::write_pages_fonts(&pages.leaves, pages.paper.width_mm, pages.paper.height_mm, &fonts, std::io::BufWriter::new(f))
            })
        });
        self.status = match made {
            Ok(()) => match ui::open_outside(&path.display().to_string()) {
                ui::Opened::Yes => ui::tf!("opening_application_system_chose", "PDF").into(),
                ui::Opened::JustNow => ui::t!("just_opened").into(),
                ui::Opened::Failed => ui::tf!("no_application_associated_file", path.display().to_string()).into(),
            },
            Err(e) => ui::tf!("cant_write_pdf", e).into(),
        };
    }

    /// The preview of one page: the paper with the text of its lines at the scale of the box
    fn print_preview(&self, look: &Look, page: usize, box_h: f32) -> gpui::Div {
        let us = look.us;
        let (pw, ph) = (self.pg.w_mm.max(1.0), self.pg.h_mm.max(1.0));
        let scale = box_h / ph; // px per mm
        let top = self.page_offsets.get(page).copied().unwrap_or(0.0);
        let bottom = self.page_offsets.get(page + 1).copied().unwrap_or(f32::MAX);
        let mut paper = div().relative().w(px(pw * scale)).h(px(ph * scale)).bg(look.c.paper).shadow_md().overflow_hidden();
        for l in self.page.lines.iter().filter(|l| l.y_mm >= top && l.y_mm < bottom) {
            let Some(first) = l.cells.iter().find(|c| !c.ch.is_control()) else { continue };
            let text: String = l.cells.iter().filter(|c| !c.ch.is_control()).map(|c| c.ch).collect();
            if text.trim().is_empty() {
                continue;
            }
            let size_mm = first.size_pt * 25.4 / 72.0;
            let x = self.left_at(l.y_mm) + first.x_mm;
            let y = l.y_mm - top - size_mm * 0.85;
            paper = paper.child(div().absolute().left(px(x * scale)).top(px(y * scale)).whitespace_nowrap()
                .text_size(px((size_mm * scale).max(1.0))).text_color(rgb(0x111111)).child(SharedString::from(text)));
        }
        let _ = us;
        paper
    }

    /// The right side of the File page when the Print view is open
    pub(crate) fn print_pane(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let look = self.rp_look(self.dark);
        let (c, us) = (look.c, look.us);
        let pages = self.page_offsets.len().max(1);
        let page = self.preview_page();
        // The settings, one under another with their labels
        let label = |t: &str| div().text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.text).child(SharedString::from(t.to_string()));
        let boxed = |t: String| look.frame(Some(238.0), false).px(px(us * 6.0)).text_size(px(us * 11.0)).text_color(c.text).child(SharedString::from(t));
        let size = match paper_name(self.pg.w_mm, self.pg.h_mm) {
            Some(n) => format!("{} ({:.1} {} x {:.1} {})", n, self.pg.w_mm.min(self.pg.h_mm) / 10.0, ui::t!("rp_cm"), self.pg.w_mm.max(self.pg.h_mm) / 10.0, ui::t!("rp_cm")),
            None => format!("{:.1} {} x {:.1} {}", self.pg.w_mm / 10.0, ui::t!("rp_cm"), self.pg.h_mm / 10.0, ui::t!("rp_cm")),
        };
        let orient = if self.pg.w_mm > self.pg.h_mm { ui::t!("pp_landscape") } else { ui::t!("pp_portrait") };
        let margins = format!(
            "{} {:.2}  {} {:.2}  {} {:.2}  {} {:.2}",
            ui::t!("rp_top"), self.pg.top_mm / 10.0, ui::t!("rp_bottom"), self.pg.bottom_mm / 10.0,
            ui::t!("rp_left"), self.pg.left_mm / 10.0, ui::t!("rp_right"), self.pg.right_mm / 10.0,
        );
        let btn = |id: &'static str, text: &str, primary: bool, cx: &mut Context<Self>| {
            let d = div().id(id).h(px(us * 24.0)).px(px(us * 14.0)).flex().items_center().justify_center().rounded(px(us * 3.0)).cursor_pointer()
                .text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).child(SharedString::from(text.to_string()));
            let d = if primary {
                d.bg(c.primary).text_color(gpui::white()).hover(move |s| s.bg(c.primary_hover))
            } else {
                d.border_1().border_color(c.control_border).text_color(c.text).hover(move |s| s.bg(c.hover))
            };
            d.on_click(cx.listener(move |t, _, _, cx| {
                if id == "pp-print" {
                    t.save_pdf(cx);
                } else {
                    t.print_system();
                }
                cx.notify()
            }))
        };
        let settings = div().flex_none().w(px(us * 270.0)).h_full().flex().flex_col().gap(px(us * 10.0)).p(px(us * 16.0)).border_r_1().border_color(c.divider)
            .child(div().text_size(px(us * 16.0)).text_color(c.text).child(ui::t!("pp_title")))
            .child(label(ui::t!("pp_printer")))
            .child(boxed(ui::t!("pp_pdf").to_string()))
            .child(label(ui::t!("pp_range")))
            .child(boxed(ui::t!("pp_all").to_string()))
            .child(label(ui::t!("pp_size")))
            .child(boxed(size))
            .child(label(ui::t!("pp_orient")))
            .child(boxed(orient.to_string()))
            .child(label(ui::t!("pp_margins")))
            .child(boxed(margins))
            .child(div().flex().flex_row().gap(px(us * 8.0)).mt(px(us * 6.0)).child(btn("pp-print", ui::t!("pp_print"), true, cx)))
            .child(div().id("pp-system").text_size(px(us * 11.0)).text_color(c.text).underline().cursor_pointer().hover(move |s| s.text_color(c.primary))
                .child(ui::t!("pp_system"))
                .on_click(cx.listener(|t, _, _, cx| {
                    t.print_system();
                    cx.notify()
                })));
        let nav = |id: &'static str, glyph: &'static str, enabled: bool, cx: &mut Context<Self>| {
            let d = div().id(id).w(px(us * 24.0)).h(px(us * 24.0)).flex().items_center().justify_center().rounded(px(us * 3.0)).text_size(px(us * 12.0))
                .text_color(if enabled { c.text } else { c.text3 }).child(glyph);
            if enabled {
                d.cursor_pointer().hover(move |s| s.bg(c.hover)).on_click(cx.listener(move |t, _, _, cx| {
                    t.print_page = if id == "pp-prev" { t.print_page.saturating_sub(1) } else { t.print_page + 1 };
                    cx.notify()
                }))
            } else {
                d
            }
        };
        let preview = div().flex_1().min_w(px(0.0)).h_full().flex().flex_col().items_center().bg(c.pane).p(px(us * 16.0)).gap(px(us * 12.0))
            .child(div().flex_1().min_h(px(0.0)).flex().items_center().justify_center().child(self.print_preview(&look, page, us * 460.0)))
            .child(div().flex().flex_row().items_center().gap(px(us * 8.0))
                .child(nav("pp-prev", "\u{2039}", page > 0, cx))
                .child(nav("pp-next", "\u{203A}", page + 1 < pages, cx))
                .child(div().text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.text).child(ui::t!("pp_page")))
                .child(div().text_size(px(us * 11.0)).text_color(c.text).child(SharedString::from(format!("{}", page + 1))))
                .child(div().text_size(px(us * 11.0)).text_color(c.text2).child(SharedString::from(ui::tf!("pp_of", pages).to_string()))));
        div().flex_1().h_full().flex().flex_row().bg(c.toolbar).child(settings).child(preview).into_any_element()
    }
}
