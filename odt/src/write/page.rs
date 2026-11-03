//! The page: `style:page-layout` with its header and footer styles, and the
//! master page with the header and footer text (ODF 1.3, 16.5 and 16.9).
//!
//! The reader works the margins out like this: the page margin of the layout
//! is the distance from the paper's edge to the header, and the body starts
//! under the header and the space below it. The model holds the second
//! (`top_mm`) and the first (`header_mm`), so the writer splits the difference
//! into the height of the header and the space under it.

use std::fmt::Write as _;

use kumihan::{HeadFoot, PageSetup};

use super::block::{items_of_blocks, items_of_paras};
use super::{hex, mm, W};

/// The space between the header and the body that is not the header's own
/// height (what LibreOffice's default page has: 0.499cm)
const GAP_MM: f32 = 5.0;

fn is_empty(h: &HeadFoot) -> bool {
    h.paragraphs.is_empty() && h.blocks.is_empty()
}

impl W<'_> {
    /// The master page, after writing the page layout to the automatic styles
    /// of `styles.xml`. The header and the footer are written here
    pub(super) fn page_styles(&mut self) -> String {
        let doc = self.doc;
        let pg = doc.page.clone().unwrap_or_default();
        self.in_styles = true;
        let hdr = !is_empty(&doc.header);
        let ftr = !is_empty(&doc.footer);
        let first_h = doc.title_pg.then(|| doc.first_header.clone().unwrap_or_default());
        let first_f = doc.title_pg.then(|| doc.first_footer.clone().unwrap_or_default());
        let has_h = hdr || first_h.as_ref().is_some_and(|h| !is_empty(h));
        let has_f = ftr || first_f.as_ref().is_some_and(|h| !is_empty(h));

        // The page layout
        let layout = self.page_layout(&pg, has_h, has_f);

        let mut m = format!(r#"<style:master-page style:name="Standard" style:page-layout-name="{layout}">"#);
        if has_h {
            m.push_str(&self.hf("style:header", &doc.header));
            if let Some(h) = &first_h {
                m.push_str(&self.hf("style:header-first", h));
            }
        }
        if has_f {
            m.push_str(&self.hf("style:footer", &doc.footer));
            if let Some(f) = &first_f {
                m.push_str(&self.hf("style:footer-first", f));
            }
        }
        m.push_str("</style:master-page>");
        self.in_styles = false;
        m
    }

    fn hf(&mut self, tag: &str, h: &HeadFoot) -> String {
        let items = if !h.blocks.is_empty() { items_of_blocks(&h.blocks) } else { items_of_paras(&h.paragraphs) };
        let body = self.items(items, "Header");
        if !h.anchors.is_empty() {
            self.note("ヘッダー・フッターの図形(odt に書けない。保存で失われる)");
        }
        format!("<{tag}>{body}</{tag}>")
    }

    fn page_layout(&mut self, pg: &PageSetup, has_h: bool, has_f: bool) -> String {
        let doc = self.doc;
        let mut a = String::new();
        let _ = write!(a, r#" fo:page-width="{}" fo:page-height="{}""#, mm(pg.w_mm), mm(pg.h_mm));
        a.push_str(r#" style:num-format="1""#);
        let _ = write!(a, r#" style:print-orientation="{}""#, if pg.w_mm > pg.h_mm { "landscape" } else { "portrait" });
        // The reader takes the margin of the layout for the position of the header
        let top = if has_h { pg.header_mm } else { pg.top_mm };
        let bottom = if has_f { pg.footer_mm } else { pg.bottom_mm };
        let _ = write!(
            a,
            r#" fo:margin-top="{}" fo:margin-bottom="{}" fo:margin-left="{}" fo:margin-right="{}""#,
            mm(top),
            mm(bottom),
            mm(pg.left_mm),
            mm(pg.right_mm)
        );
        if let Some(c) = &doc.page_color {
            let _ = write!(a, r#" fo:background-color="{}""#, hex(c));
        }
        let _ = write!(a, r#" style:writing-mode="{}""#, if doc.vertical { "tb-rl" } else { "lr-tb" });
        a.push_str(r#" style:footnote-max-height="0mm""#);
        let mut inner = String::new();
        if pg.cols() > 1 {
            let _ = write!(inner, r#"<style:columns fo:column-count="{}" fo:column-gap="{}"/>"#, pg.cols(), mm(kumihan::COLUMN_GAP_MM));
        }
        inner.push_str(concat!(
            r##"<style:footnote-sep style:width="0.018cm" style:distance-before="0.1cm" style:distance-after="0.1cm" "##,
            r##"style:adjustment="left" style:rel-width="25%" style:color="#000000"/>"##
        ));
        let mut x = format!("<style:page-layout-properties{a}>{inner}</style:page-layout-properties>");
        if has_h {
            let total = (pg.top_mm - pg.header_mm).max(0.0);
            let gap = total.min(GAP_MM);
            let _ = write!(
                x,
                r#"<style:header-style><style:header-footer-properties fo:min-height="{}" fo:margin-left="0mm" fo:margin-right="0mm" fo:margin-bottom="{}" style:dynamic-spacing="false"/></style:header-style>"#,
                mm(total - gap),
                mm(gap)
            );
        }
        if has_f {
            let total = (pg.bottom_mm - pg.footer_mm).max(0.0);
            let gap = total.min(GAP_MM);
            let _ = write!(
                x,
                r#"<style:footer-style><style:header-footer-properties fo:min-height="{}" fo:margin-left="0mm" fo:margin-right="0mm" fo:margin-top="{}" style:dynamic-spacing="false"/></style:footer-style>"#,
                mm(total - gap),
                mm(gap)
            );
        }
        if pg.line_pitch_pt > 0.0 || pg.char_grid {
            self.note("行グリッド・文字グリッド(odt に書いていない。保存で失われる)");
        }
        if pg.first_top_mm.is_some() || pg.first_bottom_mm.is_some() {
            // The first page's own margins follow from its own header and footer
        }
        self.raw_auto(format!("layout|{x}"), "pm", |name| {
            format!(r#"<style:page-layout style:name="{name}">{x}</style:page-layout>"#)
        })
    }
}
