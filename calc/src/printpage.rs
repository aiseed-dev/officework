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
    /// The list that is open: 1 range, 2 page size, 3 orientation, 4 margins, 5 scaling
    pub(crate) open: u8,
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
            open: 0,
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

    /// The margins of Euro-Office's list (FileMenuPanels.js cmbPaperMargins), as
    /// (left, right, top, bottom) in millimetres.
    const MARGIN_SETS: [(f32, f32, f32, f32); 3] = [
        (17.8, 17.8, 19.1, 19.1),
        (6.4, 6.4, 19.1, 19.1),
        (25.4, 25.4, 25.4, 25.4),
    ];

    /// A press on an entry of one of the lists: the sheet's page setup changes and the preview
    /// is made again.
    pub(crate) fn print_pick(&mut self, key: &str) {
        let Some((kind, val)) = key.split_once(':') else { return };
        let Ok(n) = val.parse::<u32>() else { return };
        if let Some(p) = self.print.as_mut() {
            p.open = 0;
        }
        if kind == "r" {
            self.print_set_range(match n {
                1 => Range::AllSheets,
                2 => Range::Selection,
                _ => Range::ActiveSheet,
            });
            return;
        }
        self.checkpoint();
        let sh = self.sheet_mut();
        match kind {
            "s" => sh.paper_size = (n != 9).then_some(n),
            "o" => sh.landscape = n == 1,
            "m" => {
                if let Some(m) = Self::MARGIN_SETS.get(n as usize) {
                    sh.margins_mm = Some(*m);
                }
            }
            "c" => {
                let (w, h) = match n {
                    1 => (Some(1), Some(1)),
                    2 => (Some(1), Some(0)),
                    3 => (Some(0), Some(1)),
                    _ => (None, None),
                };
                sh.print_scale = None;
                sh.fit_to_w = w;
                sh.fit_to_h = h;
            }
            _ => {}
        }
        self.dirty = true;
        self.print_rebuild();
    }

    pub(crate) fn print_view(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let us = self.ui_scale;
        let ch = ui::theme::chrome(self.dark, ui::theme::App::Sheet);
        let Some(p) = self.print.as_ref() else { return div() };
        let (range, page, total, open) = (p.range, p.page, p.leaves.len(), p.open);
        let sh = self.sheet();
        let range_name = match range {
            Range::ActiveSheet => ui::t!("pp_active_sheet"),
            Range::AllSheets => ui::t!("pp_all_sheets"),
            Range::Selection => ui::t!("pp_selection"),
        };
        let paper_code = sh.paper_size.unwrap_or(9);
        let size_name = crate::util::paper_mm(paper_code).map(|x| x.2).unwrap_or("A4");
        let orient_name = if sh.landscape { ui::t!("cp_landscape") } else { ui::t!("cp_portrait") };
        let now = sh.margins_mm.unwrap_or((20.0, 20.0, 20.0, 20.0));
        let same = |a: (f32, f32, f32, f32)| (a.0 - now.0).abs() < 0.2 && (a.1 - now.1).abs() < 0.2 && (a.2 - now.2).abs() < 0.2 && (a.3 - now.3).abs() < 0.2;
        let margin_names = [ui::t!("cp_margins_normal"), ui::t!("cp_margins_narrow"), ui::t!("cp_margins_wide")];
        let margin_now = Self::MARGIN_SETS.iter().position(|m| same(*m));
        let margin_name = margin_now.map(|i| margin_names[i]).unwrap_or(ui::t!("cp_custom"));
        let scaling_now = match (sh.fit_to_w, sh.fit_to_h) {
            (Some(1), Some(1)) => 1,
            (Some(1), _) => 2,
            (_, Some(1)) => 3,
            _ => 0,
        };
        let scaling_names = [ui::t!("cp_actual_size"), ui::t!("cp_fit_page"), ui::t!("cp_fit_cols"), ui::t!("cp_fit_rows")];
        let scale_name = match (scaling_now, sh.print_scale) {
            (0, Some(sc)) => format!("{sc}%"),
            (i, _) => scaling_names[i].to_string(),
        };
        let (grid, heads) = (sh.print_gridlines, sh.print_headings);
        // The lists, as (key, text, on)
        let items_of = |which: u8| -> Vec<(String, String)> {
            match which {
                1 => vec![
                    ("r:0".into(), ui::t!("pp_active_sheet").into()),
                    ("r:1".into(), ui::t!("pp_all_sheets").into()),
                    ("r:2".into(), ui::t!("pp_selection").into()),
                ],
                2 => [8u32, 9, 11, 12, 13].iter()
                    .filter_map(|c| crate::util::paper_mm(*c).map(|(w, h, n)| (format!("s:{c}"), format!("{n} ({:.1} x {:.1} cm)", w / 10.0, h / 10.0))))
                    .collect(),
                3 => vec![("o:0".into(), ui::t!("cp_portrait").into()), ("o:1".into(), ui::t!("cp_landscape").into())],
                4 => (0..3).map(|i| (format!("m:{i}"), margin_names[i].to_string())).collect(),
                _ => (0..4).map(|i| (format!("c:{i}"), scaling_names[i].to_string())).collect(),
            }
        };
        let look = ui::picklist::Look {
            bg: ch.toolbar, border: ch.border, fg: ch.text, dim: ch.text2, ghost: ch.text3,
            hover: ch.hover, accent: ch.accent, scale: us,
        };
        let label = |t: &'static str| {
            div().mt(px(us * 12.0)).mb(px(us * 4.0)).font_weight(gpui::FontWeight::BOLD).text_size(px(us * 12.0)).child(t)
        };
        let mut dropdowns: Vec<(u8, gpui::AnyElement)> = Vec::new();
        for which in 1..=5u8 {
            if open == which {
                let items = items_of(which);
                let list = ui::picklist::panel(&look, None, None, None, &items, usize::MAX, |_| ui::picklist::Deco::default(), cx,
                    |this: &mut Calc, key, _cx| this.print_pick(key));
                dropdowns.push((which, list.into_any_element()));
            }
        }
        let mut combo = |which: u8, id: &'static str, text: String, cx: &mut Context<Self>| {
            let c = ui::controls::combo(id, text, open == which, true, &ch, us, cx, move |this, _| {
                if let Some(p) = this.print.as_mut() {
                    p.open = if p.open == which { 0 } else { which };
                }
            });
            let list = dropdowns.iter().position(|(w, _)| *w == which).map(|i| dropdowns.remove(i).1);
            div().relative().child(c).children(list.map(|l| {
                gpui::deferred(div().absolute().top(px(us * 26.0)).left_0().w_full().child(l)).with_priority(3)
            }))
        };
        let btn = |id: &'static str, text: SharedString, primary: bool| {
            div().id(id).flex_1().h(px(us * 28.0)).px(px(us * 8.0)).flex().items_center().justify_center().rounded_sm()
                .cursor_pointer().text_size(px(us * 12.0))
                .when(primary, |d| d.bg(ch.primary).text_color(gpui::white()))
                .when(!primary, |d| d.bg(ch.hover).text_color(ch.text))
                .child(text)
        };
        let settings = div().w(px(us * 280.0)).flex_none().flex().flex_col().justify_between().h_full()
            .child(div().flex().flex_col().px(px(us * 8.0))
                .child(div().text_size(px(us * 18.0)).mb(px(us * 4.0)).child(ui::t!("print")))
                .child(label(ui::t!("pp_print_range")))
                .child(combo(1, "pp-range", range_name.to_string(), cx))
                .child(label(ui::t!("cp_page_size")))
                .child(combo(2, "pp-size", size_name.to_string(), cx))
                .child(label(ui::t!("cp_orientation")))
                .child(combo(3, "pp-orient", orient_name.to_string(), cx))
                .child(label(ui::t!("cp_margins")))
                .child(combo(4, "pp-margins", margin_name.to_string(), cx))
                .child(label(ui::t!("cp_scaling")))
                .child(combo(5, "pp-scaling", scale_name, cx))
                .child(div().mt(px(us * 12.0)).child(ui::ribbonw::check_box("pp-grid", ui::t!("cp_grid"), grid, false, &ch, us, cx, |this, on, _| {
                    this.checkpoint();
                    this.sheet_mut().print_gridlines = on;
                    this.dirty = true;
                    this.print_rebuild();
                })))
                .child(div().mt(px(us * 6.0)).child(ui::ribbonw::check_box("pp-heads", ui::t!("cp_headings"), heads, false, &ch, us, cx, |this, on, _| {
                    this.checkpoint();
                    this.sheet_mut().print_headings = on;
                    this.dirty = true;
                    this.print_rebuild();
                })))
                .child(div().mt(px(us * 12.0)).child(btn("pp-setup", ui::t!("ps_title").into(), false).on_click(cx.listener(|this, _, _, cx| {
                    this.open_page_setup();
                    cx.notify();
                })))))
            .child(div().flex().flex_row().gap(px(us * 8.0)).p(px(us * 8.0)).border_t_1().border_color(ch.border)
                .child(btn("pp-print", ui::t!("cp_to_pdf").into(), true).on_click(cx.listener(|this, _, _, cx| {
                    this.print_go(cx);
                    cx.notify();
                }))));
        let nav = div().flex().flex_row().items_center().gap(px(us * 10.0))
            .child(btn("pp-prev", "◀".into(), false).w(px(us * 36.0)).flex_none().on_click(cx.listener(|this, _, _, cx| {
                this.print_turn(-1);
                cx.notify();
            })))
            .child(SharedString::from(ui::tf!("page", if total == 0 { 0 } else { page + 1 }, total)))
            .child(btn("pp-next", "▶".into(), false).w(px(us * 36.0)).flex_none().on_click(cx.listener(|this, _, _, cx| {
                this.print_turn(1);
                cx.notify();
            })));
        let (pw, ph) = self.print.as_ref()
            .and_then(|p| p.leaves.get(p.page).map(|(_, pa)| (pa.width_mm, pa.height_mm)))
            .unwrap_or((210.0, 297.0));
        // The page fits the room right of the settings, whatever its shape
        let room_w = (self.view_w_px - us * (260.0 + 280.0 + 96.0)).max(us * 200.0);
        let mut height = us * 560.0;
        if height * pw / ph > room_w {
            height = room_w * ph / pw;
        }
        let width = height * pw / ph;
        let dim = ch.text2;
        let shown = match self.print.as_ref().and_then(|p| p.image.clone()) {
            Some(img) => div().w(px(width)).h(px(height)).bg(gpui::white()).border_1().border_color(ch.border).shadow_sm()
                .child(gpui::img(img).w(px(width)).h(px(height))),
            None => div().w(px(width)).h(px(height)).bg(gpui::white()).border_1().border_color(ch.border)
                .p(px(us * 12.0)).text_color(dim)
                .child(SharedString::from(self.print.as_ref().and_then(|p| p.note.clone()).unwrap_or_default())),
        };
        div().flex().flex_row().gap(px(us * 16.0))
            .child(settings.min_h(px(us * 760.0)).border_r_1().border_color(ch.border))
            .child(div().flex_1().flex().flex_col().items_center().gap(px(us * 10.0)).pt(px(us * 16.0)).child(shown).child(nav))
    }
}
