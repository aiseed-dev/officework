//! File > Print as Euro-Office draws it (PrintWithPreview.js): the column of settings, and the
//! preview of the page with the buttons to go to the next and the previous one. Our printing is the
//! PDF: the printer is "Print to PDF", the range is all pages, and the paper, the orientation and
//! the margins are those of the document (shown, not changed here). "Print using the system dialog"
//! writes the PDF to a temporary file and opens it with the machine's viewer, which has the dialog.
//! The preview shows the page picture that the document view and the PDF are made from.

use crate::rpanel::Look;
use crate::*;

/// A length in mm as centimetres with at most two decimals, trailing zeros dropped
fn cm(mm: f32) -> String {
    let t = format!("{:.2}", mm / 10.0);
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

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

    /// The preview of one page: the picture of the page that the document view shows and the PDF
    /// prints (`page_picture`, made from the same page leaves), scaled to the box. The box is
    /// `room_w` x `room_h` px at most; the page keeps its shape inside it.
    fn print_preview(&mut self, look: &Look, page: usize, room_w: f32, room_h: f32) -> gpui::Div {
        let c = look.c;
        let (w_mm, h_mm) = self
            .pages_now()
            .and_then(|l| l.get(page).and_then(|leaf| leaf.size_mm))
            .or_else(|| self.page_papers.get(page).map(|q| (q.width_mm, q.height_mm)))
            .unwrap_or((self.pg.w_mm, self.pg.h_mm));
        let (w_mm, h_mm) = (w_mm.max(1.0), h_mm.max(1.0));
        let pxmm = (room_w / w_mm).min(room_h / h_mm);
        let mut paper = div().relative().w(px(w_mm * pxmm)).h(px(h_mm * pxmm)).bg(c.paper).border_1().border_color(c.control_border).overflow_hidden();
        // Twice the pixels the box has, so that a high resolution screen is sharp
        let bai = pxmm * 2.0;
        if let Some((pic, _, _)) = self.page_picture(page, bai) {
            paper = paper.child(gpui::img(pic).absolute().left(px(0.0)).top(px(0.0)).w(px(w_mm * pxmm)).h(px(h_mm * pxmm)));
        }
        // Only the page shown stays, as the document view does for its pages
        let now = (bai * 100.0).round() as u32;
        let drop = &mut self.pic_drop;
        self.pic_cache.retain(|(k, b), v| {
            let keep = *b == now && *k == page;
            if !keep {
                drop.push(v.clone());
            }
            keep
        });
        paper
    }

    /// The right side of the File page when the Print view is open
    pub(crate) fn print_pane(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let look = self.rp_look(self.dark);
        let (c, us) = (look.c, look.us);
        let pages = self.page_offsets.len().max(1);
        let page = self.preview_page();
        // The settings column of Euro-Office: 280 px wide, 12 px above and 16 px at the sides, bold
        // labels over 248 px boxes with 16 px under each. Printer, range, size, orientation and
        // margins are shown as boxes that cannot be opened because this program prints the PDF of
        // the document as it is.
        let label = |t: &str| div().text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.text).pb(px(us * 4.0)).child(SharedString::from(t.to_string()));
        let boxed = |id: &'static str, t: String, cx: &mut Context<Self>| {
            div().w(px(us * 248.0)).mb(px(us * 16.0)).child(ui::controls::combo(id, t, false, false, &c, us, cx, |_: &mut Writer, _| {}))
        };
        let size = match paper_name(self.pg.w_mm, self.pg.h_mm) {
            Some(n) => format!("{} ({} x {} {})", n, cm(self.pg.w_mm.min(self.pg.h_mm)), cm(self.pg.w_mm.max(self.pg.h_mm)), ui::t!("rp_cm")),
            None => format!("{} x {} {}", cm(self.pg.w_mm), cm(self.pg.h_mm), ui::t!("rp_cm")),
        };
        let orient = if self.pg.w_mm > self.pg.h_mm { ui::t!("pp_landscape") } else { ui::t!("pp_portrait") };
        let margins = format!(
            "{} {}  {} {}  {} {}  {} {}",
            ui::t!("rp_top"), cm(self.pg.top_mm), ui::t!("rp_bottom"), cm(self.pg.bottom_mm),
            ui::t!("rp_left"), cm(self.pg.left_mm), ui::t!("rp_right"), cm(self.pg.right_mm),
        );
        let btn = |id: &'static str, text: &str, primary: bool, w: Option<f32>, cx: &mut Context<Self>| {
            let d = div().id(id).h(px(us * 22.0)).px(px(us * 12.0)).flex().items_center().justify_center().rounded(px(us * 3.0)).cursor_pointer()
                .text_size(px(us * 11.0)).child(SharedString::from(text.to_string()));
            let d = if let Some(w) = w { d.w(px(us * w)) } else { d.min_w(px(us * 96.0)) };
            let d = if primary {
                d.bg(c.primary).text_color(gpui::white()).hover(move |s| s.bg(c.primary_hover))
            } else {
                d.border_1().border_color(c.control_border).text_color(c.text).hover(move |s| s.bg(c.hover))
            };
            d.on_click(cx.listener(move |t, _, _, cx| {
                if id == "pp-pdf" {
                    t.save_pdf(cx);
                } else {
                    t.print_system();
                }
                cx.notify()
            }))
        };
        let settings = div().flex_none().w(px(us * 280.0)).h_full().flex().flex_col().px(px(us * 16.0)).py(px(us * 12.0)).border_r_1().border_color(c.divider)
            .child(div().text_size(px(us * 16.0)).text_color(c.text).mt(px(us * 6.0)).mb(px(us * 20.0)).child(ui::t!("pp_title")))
            .child(label(ui::t!("pp_printer")))
            .child(boxed("pp-printer", ui::t!("pp_pdf").to_string(), cx))
            .child(label(ui::t!("pp_range")))
            .child(boxed("pp-range", ui::t!("pp_all").to_string(), cx))
            .child(label(ui::t!("pp_size")))
            .child(boxed("pp-size", size, cx))
            .child(label(ui::t!("pp_orient")))
            .child(div().w(px(us * 150.0)).mb(px(us * 16.0)).child(ui::controls::combo("pp-orient", orient.to_string(), false, false, &c, us, cx, |_: &mut Writer, _| {})))
            .child(label(ui::t!("pp_margins")))
            .child(boxed("pp-margins", margins, cx))
            .child(div().id("pp-system").mb(px(us * 9.0)).text_size(px(us * 11.0)).text_color(c.primary).cursor_pointer().hover(move |s| s.underline())
                .child(ui::t!("pp_system"))
                .on_click(cx.listener(|t, _, _, cx| {
                    t.print_system();
                    cx.notify()
                })))
            .child(div().flex().flex_row().gap(px(us * 8.0)).mt(px(us * 24.0))
                .child(btn("pp-print", ui::t!("pp_print"), true, Some(96.0), cx))
                .child(btn("pp-pdf", ui::t!("pp_pdf"), false, None, cx)));
        let nav = |id: &'static str, chev: &'static str, enabled: bool, cx: &mut Context<Self>| {
            let d = div().id(id).w(px(us * 20.0)).h(px(us * 20.0)).flex().items_center().justify_center().rounded(px(us * 3.0))
                .opacity(if enabled { 1.0 } else { c.disabled_opacity }).text_size(px(us * 16.0)).text_color(c.icon).child(chev);
            if enabled {
                d.cursor_pointer().hover(move |s| s.bg(c.hover)).on_click(cx.listener(move |t, _, _, cx| {
                    t.print_page = if id == "pp-prev" { t.print_page.saturating_sub(1) } else { t.print_page + 1 };
                    cx.notify()
                }))
            } else {
                d
            }
        };
        // The page is as large as the room allows (the box is 29 px from the settings and the
        // top, the navigation row takes 50 px), with a 1 px grey line round it
        let room_w = (self.view_w_px - 262.0 - 280.0 - 62.0).max(100.0);
        let room_h = (self.view_h_px + 136.0 - 76.0 - 50.0 - 40.0).max(100.0);
        let shown = self.print_preview(&look, page, us * room_w, us * room_h);
        let preview = div().flex_1().min_w(px(0.0)).h_full().flex().flex_col().bg(c.toolbar)
            .child(div().flex_1().min_h(px(0.0)).flex().items_start().justify_center().pt(px(us * 20.0)).child(shown))
            .child(div().h(px(us * 50.0)).flex().flex_row().items_start().pl(px(us * 20.0)).pt(px(us * 10.0)).gap(px(us * 4.0))
                .child(nav("pp-prev", "\u{2039}", page > 0, cx))
                .child(nav("pp-next", "\u{203A}", page + 1 < pages, cx))
                .child(div().h(px(us * 20.0)).flex().items_center().ml(px(us * 10.0)).text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.text).child(ui::t!("pp_page")))
                .child(div().w(px(us * 50.0)).ml(px(us * 4.0)).child(ui::controls::field(format!("{}", page + 1), false, true, &c, us)))
                .child(div().h(px(us * 20.0)).flex().items_center().ml(px(us * 4.0)).text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.text).child(SharedString::from(ui::tf!("pp_of", pages).to_string()))));
        div().flex_1().h_full().flex().flex_row().bg(c.toolbar).child(settings).child(preview).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    /// The print preview draws the page leaves the document view and the PDF are made from:
    /// `pages_now` gives the leaves, and `page_picture` draws one of them
    #[gpui::test]
    fn the_print_preview_draws_the_pages_the_pdf_is_written_from(cx: &mut gpui::TestAppContext) {
        let w = cx.update(|cx| cx.new(|cx| Writer::new(None, cx)));
        w.update(cx, |this, _cx| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/報告書.docx");
            let bytes = std::fs::read(&path).expect("the sample report");
            let (doc, _) = ooxml::read(std::io::Cursor::new(bytes)).expect("reads");
            this.pg = doc.page.unwrap_or_default();
            this.set_doc(doc);
            this.native = false;
            this.adopt_font();
            this.relayout_keep();
            let leaves = this.pages_now().expect("pages");
            let src = this.page_src.as_ref().expect("page source");
            assert_eq!(leaves.len(), paper::page_leaves(src).expect("leaves").len());
            let (pic, w, h) = this.page_picture(0, 1.0).expect("the preview picture of page 1");
            assert!(w > 1.0 && h > 1.0);
            let _ = pic;
        });
    }
}
