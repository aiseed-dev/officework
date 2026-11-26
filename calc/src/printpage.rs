//! Euro-Office's Print page of the File menu: the settings on the left (what to print, the
//! orientation, the page setup window) and the preview on the right with the page buttons.
//!
//! **The preview is the printing path.** The pages are the leaves `paper::grid` makes for the
//! PDF (page breaks, scaling, margins, header and footer, gridlines, headings, print area and
//! titles), drawn with the same renderer the paper uses; Print writes the PDF from the same
//! sheet. The settings are the sheet's page setup, so a save writes them (xlsx pageSetup,
//! printOptions, pageMargins, headerFooter; ods page styles).

use crate::*;
use gpui::{div, prelude::*, px, rgb, Context, SharedString};

/// What the Print button prints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Range {
    ActiveSheet,
    AllSheets,
    Selection,
}

/// The preview of the Print page.
pub(crate) struct PrintView {
    pub(crate) range: Range,
    pub(crate) page: usize,
    /// The pages the printing path makes for the range (not the pictures: those are made for
    /// the page that is shown)
    pub(crate) leaves: Vec<(paper::pdfw::Leaf, paper::Paper)>,
    pub(crate) paper: paper::Paper,
    pub(crate) font: Vec<u8>,
    pub(crate) image: Option<std::sync::Arc<gpui::Image>>,
    /// What is wrong, when there is nothing to show
    pub(crate) note: Option<String>,
}

impl Calc {
    /// The sheet as it is printed for a range: the selection is a print area of its own.
    fn print_sheet(&self, range: Range) -> (book::Sheet, paper::Paper, paper::grid::PrintSetup) {
        let mut sh = self.book.sheets[self.active].clone();
        if range == Range::Selection && self.anchor.is_some() {
            let (a, b) = self.sel_rect();
            sh.print_areas = vec![(a, b)];
        }
        let (paper, _) = self.paper_of_sheet();
        let setup = paper::grid::PrintSetup {
            areas: sh.print_areas.clone(),
            margins_mm: sh.margins_mm,
            date1904: self.book.date1904,
            col_basis: self.book.col_basis,
            default_pt: self.default_pt(),
            theme: self.book.theme.clone(),
            default_font: self.book.default_font.as_ref().map(|(n, _)| n.clone()).unwrap_or_default(),
            as_libreoffice: self.book.print_as_libreoffice,
        };
        (sh, paper, setup)
    }

    pub(crate) fn print_open(&mut self) {
        self.commit();
        self.file_view = 6;
        self.print = Some(PrintView {
            range: Range::ActiveSheet,
            page: 0,
            leaves: Vec::new(),
            paper: paper::Paper::default(),
            font: Vec::new(),
            image: None,
            note: None,
        });
        self.print_rebuild();
    }

    /// Makes the pages again (after the range or the page setup changed) and draws the page.
    pub(crate) fn print_rebuild(&mut self) {
        let Some(range) = self.print.as_ref().map(|p| p.range) else { return };
        let font = match kumihan::font::for_document(None).and_then(|(fam, _)| kumihan::font::load(fam)) {
            Ok(d) => d,
            Err(e) => {
                if let Some(p) = self.print.as_mut() {
                    p.note = Some(e.to_string());
                }
                return;
            }
        };
        // All sheets: the preview shows the sheets one after the other, as the PDF has them
        let sheets: Vec<usize> = match range {
            Range::AllSheets => (0..self.book.sheets.len()).filter(|i| !self.book.sheets[*i].hidden).collect(),
            _ => vec![self.active],
        };
        let prev = self.active;
        let mut leaves = Vec::new();
        let mut first_paper: Option<paper::Paper> = None;
        for i in sheets {
            self.active = i;
            let (sh, paper, setup) = self.print_sheet(range);
            self.active = prev;
            first_paper.get_or_insert(paper);
            let (l, _) = paper::grid::sheet_leaves_font(&sh, &font, paper, &setup);
            leaves.extend(l.into_iter().map(|leaf| (leaf, paper)));
        }
        self.active = prev;
        let Some(p) = self.print.as_mut() else { return };
        p.font = font;
        p.note = None;
        p.paper = first_paper.unwrap_or_default();
        p.leaves = leaves;
        p.page = p.page.min(p.leaves.len().saturating_sub(1));
        if p.leaves.is_empty() {
            p.note = Some(ui::t!("nothing_print_every_sheet").to_string());
        }
        self.print_draw();
    }

    /// The picture of the page that is shown, made by the renderer of the paper.
    pub(crate) fn print_draw(&mut self) {
        let Some(p) = self.print.as_mut() else { return };
        p.image = p.leaves.get(p.page).and_then(|(leaf, paper)| {
            let (w, h) = (paper.width_mm, paper.height_mm);
            // 3 pixels to the millimetre: an A4 page is about 630 by 890
            paper::e::egaku_with(leaf, w, h, 3.0, Some(&p.font)).png().ok()
        }).map(|png| std::sync::Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)));
    }

    pub(crate) fn print_go(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.print.as_ref().map(|p| p.range) else { return };
        match range {
            Range::AllSheets => {
                let ask = cx.background_executor().spawn(async {
                    rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name("book.pdf").save_file()
                });
                cx.spawn(async move |this, cx| {
                    let r = ask.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(p) = r {
                            this.status = match this.write_book_pdf(&p) {
                                Ok(s) => s.into(),
                                Err(e) => ui::tf!("cant_write_pdf", e).into(),
                            };
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            // The selection is printed as the print area, which is put back afterwards
            Range::Selection if self.anchor.is_some() => self.save_pdf_range(cx, true),
            _ => self.save_pdf(cx),
        }
    }

    /// Settings: what to print.
    pub(crate) fn print_set_range(&mut self, r: Range) {
        if let Some(p) = self.print.as_mut() {
            p.range = r;
            p.page = 0;
        }
        self.print_rebuild();
    }

    pub(crate) fn print_turn(&mut self, delta: i64) {
        if let Some(p) = self.print.as_mut() {
            let n = p.leaves.len() as i64;
            p.page = (p.page as i64 + delta).clamp(0, (n - 1).max(0)) as usize;
        }
        self.print_draw();
    }

    pub(crate) fn print_view(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let us = self.ui_scale;
        let (fg, dim, chip) = (rgb(0x444B52), rgb(0x66707A), rgb(0xE2E6EA));
        let Some(p) = self.print.as_ref() else { return div() };
        let (range, page, total) = (p.range, p.page, p.leaves.len());
        let landscape = self.sheet().landscape;
        let radio = |id: &'static str, text: &'static str, on: bool, r: Range, cx: &mut Context<Self>| {
            div().id(id).flex().flex_row().items_center().gap(px(us * 6.0)).h(px(us * 24.0)).cursor_pointer()
                .child(div().w(px(us * 14.0)).h(px(us * 14.0)).rounded_full().border_1()
                    .border_color(if on { rgb(0x1B6E3C) } else { rgb(0xC6CDD3) }).bg(gpui::white())
                    .flex().items_center().justify_center()
                    .children(on.then(|| div().w(px(us * 6.0)).h(px(us * 6.0)).rounded_full().bg(rgb(0x1B6E3C)))))
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.print_set_range(r);
                    cx.notify();
                }))
        };
        let button = |id: &'static str, text: SharedString, primary: bool| {
            div().id(id).h(px(us * 28.0)).px(px(us * 14.0)).flex().items_center().justify_center().rounded_sm()
                .cursor_pointer().text_size(px(us * 12.5))
                .when(primary, |d| d.bg(rgb(0x1B6E3C)).text_color(gpui::white()).font_weight(gpui::FontWeight::BOLD))
                .when(!primary, |d| d.bg(chip).text_color(fg))
                .child(text)
        };
        let header = |t: &'static str| div().mt(px(us * 8.0)).font_weight(gpui::FontWeight::BOLD).child(t);
        let orientation = if landscape { ui::t!("landscape") } else { ui::t!("portrait") };
        let mut orient_text = orientation.to_string();
        if let Some(c) = orient_text.get(..1) {
            orient_text = format!("{}{}", c.to_uppercase(), &orient_text[1..]);
        }
        let settings = div().w(px(us * 260.0)).flex().flex_col().gap(px(us * 4.0))
            .child(button("pp-print", ui::t!("print").into(), true)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.print_go(cx);
                    cx.notify();
                })))
            .child(header(ui::t!("pp_print_range")))
            .child(radio("pp-r0", ui::t!("pp_active_sheet"), range == Range::ActiveSheet, Range::ActiveSheet, cx))
            .child(radio("pp-r1", ui::t!("pp_all_sheets"), range == Range::AllSheets, Range::AllSheets, cx))
            .child(radio("pp-r2", ui::t!("pp_selection"), range == Range::Selection, Range::Selection, cx))
            .child(header(ui::t!("ps_orientation")))
            .child(button("pp-orient", orient_text.into(), false).on_click(cx.listener(|this, _, _, cx| {
                this.checkpoint();
                let sh = this.sheet_mut();
                sh.landscape = !sh.landscape;
                this.dirty = true;
                this.print_rebuild();
                cx.notify();
            })))
            .child(div().h(px(us * 6.0)))
            .child(button("pp-setup", ui::t!("ps_title").into(), false).on_click(cx.listener(|this, _, _, cx| {
                this.open_page_setup();
                cx.notify();
            })));
        let nav = div().flex().flex_row().items_center().gap(px(us * 10.0))
            .child(button("pp-prev", "◀".into(), false).on_click(cx.listener(|this, _, _, cx| {
                this.print_turn(-1);
                cx.notify();
            })))
            .child(SharedString::from(ui::tf!("page", if total == 0 { 0 } else { page + 1 }, total)))
            .child(button("pp-next", "▶".into(), false).on_click(cx.listener(|this, _, _, cx| {
                this.print_turn(1);
                cx.notify();
            })));
        let (pw, ph) = self.print.as_ref()
            .and_then(|p| p.leaves.get(p.page).map(|(_, pa)| (pa.width_mm, pa.height_mm)))
            .unwrap_or((210.0, 297.0));
        let height = us * 560.0;
        let width = height * pw / ph;
        let shown = match self.print.as_ref().and_then(|p| p.image.clone()) {
            Some(img) => div().w(px(width)).h(px(height)).bg(gpui::white()).border_1().border_color(rgb(0xC6CDD3)).shadow_sm()
                .child(gpui::img(img).w(px(width)).h(px(height))),
            None => div().w(px(width)).h(px(height)).bg(gpui::white()).border_1().border_color(rgb(0xC6CDD3))
                .p(px(us * 12.0)).text_color(dim)
                .child(SharedString::from(self.print.as_ref().and_then(|p| p.note.clone()).unwrap_or_default())),
        };
        div().flex().flex_row().gap(px(us * 32.0)).child(settings)
            .child(div().flex_1().flex().flex_col().items_center().gap(px(us * 10.0)).child(shown).child(nav))
    }
}
