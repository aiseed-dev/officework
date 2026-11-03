//! Paragraphs and their text: `text:p` and `text:h` with their automatic
//! styles, the runs as `text:span`, and the marks inside a line (tabs, line
//! breaks, spaces, page numbers, notes, links, ruby, pictures that stand in
//! the line).
//!
//! **White space.** An odt collapses it (ODF 1.3, 6.1.2): a run of spaces is
//! one space, and none counts at the start of a paragraph or after a tab or a
//! line break. The reader does that, so the writer writes the first space of
//! a run of spaces as a plain space only when a visible character comes
//! before it and something comes after it; the other spaces are `text:s`.

use std::fmt::Write as _;

use kumihan::{
    BorderPen, FootnoteRef, ListKind, ParaStyle, Paragraph, PenColor, Run, TabKind, TextDir, PAGES_MARK, PAGE_MARK,
};

use super::{esc, hex, pt, text_align, trim, twips, W};

/// Which indents the list level of the paragraph already gives
#[derive(Clone, Copy, Default)]
pub(crate) struct Skip {
    pub left: bool,
    pub first: bool,
}

/// The highlight colours of Word, by name
fn highlight(name: &str) -> Option<String> {
    let hex = match name {
        "yellow" => "FFFF00",
        "green" => "00FF00",
        "cyan" => "00FFFF",
        "magenta" => "FF00FF",
        "blue" => "0000FF",
        "red" => "FF0000",
        "darkBlue" => "000080",
        "darkCyan" => "008080",
        "darkGreen" => "008000",
        "darkMagenta" => "800080",
        "darkRed" => "800000",
        "darkYellow" => "808000",
        "darkGray" => "808080",
        "lightGray" => "C0C0C0",
        "black" => "000000",
        "white" => "FFFFFF",
        h if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) => h,
        _ => return None,
    };
    Some(format!("#{}", hex.to_ascii_lowercase()))
}

/// The border of one side as `fo:border-*` says it
fn pen_border(pen: &BorderPen, w_default: f32) -> Option<String> {
    let name = *kumihan::BORDER_STYLES.get(pen.style as usize)?;
    if matches!(name, "nil" | "none") {
        return Some("none".into());
    }
    let w = pen.sz.map(|s| s as f32 / 8.0).unwrap_or(w_default).max(0.25);
    let kind = match name {
        "double" | "thinThickSmallGap" | "thickThinSmallGap" => "double",
        "dotted" => "dotted",
        "dashed" | "dotDash" | "dotDotDash" | "dashSmallGap" => "dashed",
        _ => "solid",
    };
    let c = match pen.color {
        PenColor::Rgb([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => "#000000".into(),
    };
    Some(format!("{}pt {kind} {c}", trim(w, 2)))
}

/// A field written as an element around the text of its result
struct FieldSpan {
    from: usize,
    to: usize,
    open: String,
    close: String,
}

/// One atom of the text of a paragraph
#[derive(Clone, Copy, PartialEq)]
enum A {
    Ch(char),
    /// The mark of a note: the run that holds it
    Note,
}

#[derive(Clone, Copy)]
struct Atom {
    a: A,
    run: usize,
    off: usize,
}

impl W<'_> {
    /// The properties of a paragraph as the content of its automatic style
    pub(crate) fn para_props(&mut self, p: &Paragraph, skip: Skip, in_list: bool) -> String {
        let mut a = String::new();
        // Alignment
        if p.align_itta || p.align != kumihan::Align::Left {
            let _ = write!(a, r#" fo:text-align="{}""#, text_align(p.align));
        }
        // Indents
        let left = if p.left_twips != 0 {
            p.left_twips
        } else if !in_list && p.indent > 0 {
            i32::from(p.indent) * 420
        } else {
            0
        };
        if !skip.left && (p.ind_itta || left != 0) {
            let _ = write!(a, r#" fo:margin-left="{}""#, twips(left));
        }
        if p.right_twips != 0 {
            let _ = write!(a, r#" fo:margin-right="{}""#, twips(p.right_twips));
        }
        if !skip.first && (p.ind_itta || p.first_line_twips != 0) {
            let _ = write!(a, r#" fo:text-indent="{}""#, twips(p.first_line_twips));
        }
        if p.before_itta || p.space_before_pt != 0.0 {
            let _ = write!(a, r#" fo:margin-top="{}""#, pt(p.space_before_pt));
        }
        if p.after_itta || p.space_after_pt != 0.0 {
            let _ = write!(a, r#" fo:margin-bottom="{}""#, pt(p.space_after_pt));
        }
        // Contextual spacing is compared by the named style, which the paragraph is written
        // under (`para`): without a named style the property is not written
        if p.contextual_spacing == Some(true) && p.style_id.is_some() {
            a.push_str(r#" style:contextual-spacing="true""#);
        }
        // Line height
        match p.line_pt {
            Some((v, true)) => {
                let _ = write!(a, r#" fo:line-height="{}""#, pt(v));
            }
            Some((v, false)) => {
                let _ = write!(a, r#" style:line-height-at-least="{}""#, pt(v));
            }
            None => {
                if p.line_spacing > 0.0 && (p.line_spacing - 1.0).abs() > 0.001 {
                    let _ = write!(a, r#" fo:line-height="{}%""#, trim(p.line_spacing * 100.0, 1));
                } else if p.line_itta {
                    a.push_str(r#" fo:line-height="100%""#);
                }
            }
        }
        // East Asian line breaking
        match p.flags.kinsoku {
            Some(true) => a.push_str(r#" style:line-break="strict""#),
            Some(false) => a.push_str(r#" style:line-break="normal""#),
            None => {}
        }
        match p.flags.overflow_punct {
            Some(true) => a.push_str(r#" style:punctuation-wrap="hanging""#),
            Some(false) => a.push_str(r#" style:punctuation-wrap="simple""#),
            None => {}
        }
        if p.auto_space_de == Some(false) && p.auto_space_dn == Some(false) {
            a.push_str(r#" style:text-autospace="none""#);
        }
        if p.flags.word_wrap == Some(false) {
            a.push_str(r#" fo:word-wrap="break-word""#);
        }
        if p.flags.bidi == Some(true) {
            a.push_str(r#" style:writing-mode="rl-tb""#);
        } else if let Some(d) = p.flags.text_dir {
            let wm = match d {
                TextDir::LrTb | TextDir::LrTbV => "lr-tb",
                TextDir::TbRl | TextDir::TbRlV => "tb-rl",
                TextDir::TbLrV => "tb-lr",
                TextDir::BtLr => "",
            };
            if !wm.is_empty() {
                let _ = write!(a, r#" style:writing-mode="{wm}""#);
            }
        }
        if p.page_break_before {
            a.push_str(r#" fo:break-before="page""#);
        }
        match p.keep_next {
            Some(true) => a.push_str(r#" fo:keep-with-next="always""#),
            Some(false) => a.push_str(r#" fo:keep-with-next="auto""#),
            None => {}
        }
        match p.keep_lines {
            Some(true) => a.push_str(r#" fo:keep-together="always""#),
            Some(false) => a.push_str(r#" fo:keep-together="auto""#),
            None => {}
        }
        match p.widow_control {
            Some(true) => a.push_str(r#" fo:orphans="2" fo:widows="2""#),
            Some(false) => a.push_str(r#" fo:orphans="0" fo:widows="0""#),
            None => {}
        }
        if let Some(c) = &p.shade {
            let _ = write!(a, r#" fo:background-color="{}""#, hex(c));
        }
        // Borders
        let b = &p.border;
        if let Some(pens) = b.pens_to_write() {
            for (k, side) in ["top", "left", "bottom", "right"].iter().enumerate() {
                if let Some(v) = pens[k].as_ref().and_then(|pen| pen_border(pen, b.w_pt)) {
                    let _ = write!(a, r#" fo:border-{side}="{v}""#);
                }
            }
        } else if b.aru() {
            let line = format!("{}pt solid #000000", trim(b.w_pt.max(0.25), 2));
            for (on, side) in [(b.top, "top"), (b.left, "left"), (b.bottom, "bottom"), (b.right, "right")] {
                let _ = write!(a, r#" fo:border-{side}="{}""#, if on { line.as_str() } else { "none" });
            }
        }
        if b.aru() && b.space_pt > 0.0 {
            let _ = write!(a, r#" fo:padding="{}""#, pt(b.space_pt));
        }
        let mut inner = String::new();
        if !p.tab_stops.is_empty() {
            inner.push_str("<style:tab-stops>");
            for t in &p.tab_stops {
                let _ = write!(inner, r#"<style:tab-stop style:position="{}""#, twips(t.twips));
                match t.kind {
                    TabKind::Left => {}
                    TabKind::Center => inner.push_str(r#" style:type="center""#),
                    TabKind::Right => inner.push_str(r#" style:type="right""#),
                    TabKind::Decimal => inner.push_str(r#" style:type="char" style:char=".""#),
                }
                if let Some(c) = t.leader {
                    let style = if c == '.' || c == '\u{00B7}' { "dotted" } else { "solid" };
                    let _ = write!(inner, r#" style:leader-style="{style}" style:leader-text="{}""#, esc(&c.to_string()));
                }
                inner.push_str("/>");
            }
            inner.push_str("</style:tab-stops>");
        }
        if p.dropcap {
            inner.push_str(r#"<style:drop-cap style:lines="3" style:length="1" style:distance="2mm"/>"#);
        }
        if a.is_empty() && inner.is_empty() {
            return String::new();
        }
        if inner.is_empty() {
            format!("<style:paragraph-properties{a}/>")
        } else {
            format!("<style:paragraph-properties{a}>{inner}</style:paragraph-properties>")
        }
    }

    /// The attributes of the text properties of a run. A piece of text with
    /// East Asian letters takes the East Asian properties, one with the other
    /// letters the Western ones, and one with both takes both
    fn run_props(&mut self, r: &Run) -> String {
        let (mut latin, mut asian) = (false, false);
        for c in r.text.chars() {
            if matches!(c, ' ' | '\t' | '\n') {
                continue;
            }
            if kumihan::font::east_asian_slot(c, false) {
                asian = true;
            } else {
                latin = true;
            }
        }
        if !latin && !asian {
            latin = true;
        }
        self.run_props_for(r, latin, asian)
    }

    /// The text properties of a run for the Western letters, the East Asian ones, or both
    fn run_props_for(&mut self, r: &Run, latin: bool, asian: bool) -> String {
        let mut a = String::new();
        // What the document's default style says is not said again
        let d = self.doc;
        if let Some(sz) = r.size_pt.filter(|sz| d.size_pt != Some(*sz)) {
            if latin {
                let _ = write!(a, r#" fo:font-size="{}""#, pt(sz));
            }
            if asian {
                let _ = write!(a, r#" style:font-size-asian="{}""#, pt(sz));
            }
        }
        if let Some(f) = &r.font {
            if latin && d.font_latin.as_deref() != Some(f.as_str()) {
                let n = self.font(f, false);
                let _ = write!(a, r#" style:font-name="{}""#, esc(&n));
            }
            if asian && !(d.font.as_deref() == Some(f.as_str()) && d.font != d.font_latin) {
                let n = self.font(f, true);
                let _ = write!(a, r#" style:font-name-asian="{}""#, esc(&n));
            }
        }
        let f = &r.fmt;
        if let Some(l) = f.lang.as_deref().filter(|_| latin) {
            match l.split_once('-') {
                Some((l, c)) => {
                    let _ = write!(a, r#" fo:language="{}" fo:country="{}""#, esc(l), esc(c));
                }
                None => {
                    let _ = write!(a, r#" fo:language="{}""#, esc(l));
                }
            }
        }
        if f.bold {
            if latin {
                a.push_str(r#" fo:font-weight="bold""#);
            }
            if asian {
                a.push_str(r#" style:font-weight-asian="bold""#);
            }
        }
        if f.italic {
            if latin {
                a.push_str(r#" fo:font-style="italic""#);
            }
            if asian {
                a.push_str(r#" style:font-style-asian="italic""#);
            }
        }
        if f.underline {
            a.push_str(r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#);
        }
        if f.strike {
            a.push_str(r#" style:text-line-through-style="solid" style:text-line-through-type="single""#);
        }
        if f.caps {
            a.push_str(r#" fo:text-transform="uppercase""#);
        }
        if f.superscript {
            a.push_str(r#" style:text-position="super 58%""#);
        } else if f.subscript {
            a.push_str(r#" style:text-position="sub 58%""#);
        }
        if let Some(c) = &f.color {
            let _ = write!(a, r#" fo:color="{}""#, hex(c));
        }
        if let Some(c) = f.highlight.as_deref().and_then(highlight) {
            let _ = write!(a, r#" fo:background-color="{c}""#);
        }
        if f.spacing_pt != 0.0 {
            let _ = write!(a, r#" fo:letter-spacing="{}""#, pt(f.spacing_pt));
        }
        if f.w_pct > 0.0 && (f.w_pct - 100.0).abs() > 0.5 {
            let _ = write!(a, r#" style:text-scale="{}%""#, trim(f.w_pct, 1));
        }
        if a.is_empty() {
            String::new()
        } else {
            format!("<style:text-properties{a}/>")
        }
    }

    /// The name of the automatic text style of a run, or none when the run
    /// says nothing
    fn span_style(&mut self, r: &Run) -> Option<String> {
        let inner = self.run_props(r);
        if inner.is_empty() {
            return None;
        }
        Some(self.auto_style("text", "T", None, "", &inner))
    }

    /// The text properties of the paragraph mark, for a paragraph with no text. The model keeps
    /// the size and the font of the mark in the one empty run of such a paragraph (as a docx
    /// does), and LibreOffice takes the height of the empty line from them
    fn mark_props(&mut self, p: &Paragraph) -> Option<String> {
        let r = if p.runs.iter().any(|r| !r.text.is_empty() || r.fmt.footnote.is_some()) {
            // A paragraph with text: the mark it was read with, if the file has one
            p.mark.as_deref()?
        } else {
            p.runs.first()?
        };
        let inner = self.run_props_for(r, true, true);
        (!inner.is_empty()).then_some(inner)
    }

    /// A paragraph or a heading. `parent` is the named style of a body
    /// paragraph here (Standard in the text, Header in a header)
    pub(crate) fn para(&mut self, p: &Paragraph, parent: &str, skip: Skip, in_list: bool) -> String {
        let (tag, base) = match p.style {
            ParaStyle::Heading(n) => ("text:h", format!("Heading_20_{}", n.clamp(1, 9))),
            ParaStyle::Title => ("text:p", "Title".to_string()),
            ParaStyle::Quote => ("text:p", "Quotations".to_string()),
            ParaStyle::Toc(n) => ("text:p", format!("Contents_20_{}", n.clamp(1, 3))),
            ParaStyle::Tof => ("text:p", "Illustration_20_Index_20_1".to_string()),
            ParaStyle::Body => ("text:p", parent.to_string()),
        };
        // An empty heading of a style that is not Heading N in the file: LibreOffice gives the
        // empty line of a paragraph under Heading N a height of the Western font (11.75pt for
        // 10pt), and that of any other style the East Asian font's (14.5pt), so it is written
        // under the plain Heading style (checked on `b49dc991`)
        let empty = p.runs.iter().all(|r| r.text.is_empty() && r.fmt.footnote.is_none());
        let base = match (&p.style, &p.style_id) {
            (ParaStyle::Heading(_), Some(id)) if self.doc.odf_source && empty && !id.starts_with("Heading_20_") => "Heading".to_string(),
            _ => base,
        };
        let mut inner = self.para_props(p, skip, in_list);
        // A paragraph that starts a section starts a page of the section's master page
        let mut attrs = String::new();
        if let Some((master, number)) = self.pending_master.take() {
            let _ = write!(attrs, r#" style:master-page-name="{}""#, esc(&master));
            if let Some(n) = number {
                let pn = format!(r#"<style:paragraph-properties style:page-number="{n}""#);
                inner = if inner.is_empty() { format!("{pn}/>") } else { inner.replacen("<style:paragraph-properties", &pn, 1) };
            }
            if inner.is_empty() {
                inner = "<style:paragraph-properties/>".to_string();
            }
        }
        // A paragraph with no text takes the height of its line from the text properties of the
        // paragraph itself (the mark's, as the model keeps them): an empty line, or one with
        // nothing but a picture in it. The mark is written too, as LibreOffice does
        let mark = self.mark_props(p);
        // (For a paragraph with text the mark is the marker style alone: the text properties of
        // the paragraph would reach the runs that say nothing of their own)
        let has_text = p.runs.iter().any(|r| !r.text.is_empty() || r.fmt.footnote.is_some());
        if let (Some(m), false) = (&mark, has_text) {
            inner.push_str(m);
        }
        let base = match &p.style_id {
            Some(id) if p.contextual_spacing == Some(true) || self.contextual_doc => self.contextual_style(id, &base),
            _ => base,
        };
        let style = if inner.is_empty() { base } else { self.auto_style("paragraph", "P", Some(&base), &attrs, &inner) };
        let mut x = format!(r#"<{tag} text:style-name="{}""#, esc(&style));
        if let Some(m) = mark.map(|m| self.auto_style("text", "T", None, "", &m)) {
            let _ = write!(x, r#" loext:marker-style-name="{}""#, esc(&m));
        }
        if let ParaStyle::Heading(n) = p.style {
            let _ = write!(x, r#" text:outline-level="{}""#, n.clamp(1, 9));
        }
        x.push('>');
        let (open, close) = self.change_wrap(p);
        x.push_str(&open);
        x.push_str(&self.inline(p));
        x.push_str(&close);
        let _ = write!(x, "</{tag}>");
        x
    }

    /// The content of a paragraph
    fn inline(&mut self, p: &Paragraph) -> String {
        // Atoms
        let mut atoms: Vec<Atom> = Vec::new();
        let mut off = 0usize;
        for (ri, r) in p.runs.iter().enumerate() {
            if r.fmt.footnote.is_some() {
                atoms.push(Atom { a: A::Note, run: ri, off });
            }
            for c in r.text.chars() {
                atoms.push(Atom { a: A::Ch(c), run: ri, off });
                off += c.len_utf8();
            }
        }
        let mut events = self.events(p);
        events.sort_by_key(|e| e.0);
        let fspans = self.field_spans(p, &atoms);
        // A mark of a change at the end keeps the space before it: the reader drops
        // the space at the end of a paragraph only when no change stands there
        let end_marked = self.tracked.suspend || events.iter().any(|e| e.0 >= off && e.1.starts_with("<text:change"));
        // Which spaces are written as they are
        let n = atoms.len();
        let mut literal = vec![false; n];
        let mut prev_other = false;
        let mut i = 0;
        while i < n {
            match atoms[i].a {
                A::Ch(' ') => {
                    let start = i;
                    while i < n && atoms[i].a == A::Ch(' ') {
                        i += 1;
                    }
                    if prev_other && (i < n || end_marked) {
                        literal[start] = true;
                    }
                    prev_other = false;
                }
                A::Ch('\t') | A::Ch('\n') => {
                    prev_other = false;
                    i += 1;
                }
                _ => {
                    prev_other = true;
                    i += 1;
                }
            }
        }
        let mut ei = 0usize;
        let mut out = String::new();
        let mut link: Option<String> = None;
        // The span being written: adjacent pieces with one style share it
        let mut cur: Option<(Option<String>, String)> = None;
        fn flush(out: &mut String, cur: &mut Option<(Option<String>, String)>) {
            if let Some((style, body)) = cur.take() {
                match style {
                    Some(s) => {
                        let _ = write!(out, r#"<text:span text:style-name="{}">{body}</text:span>"#, esc(&s));
                    }
                    None => out.push_str(&body),
                }
            }
        }
        let mut i = 0usize;
        while i < n {
            while ei < events.len() && events[ei].0 <= atoms[i].off {
                flush(&mut out, &mut cur);
                out.push_str(&events[ei].1);
                ei += 1;
            }
            let run = atoms[i].run;
            let mut j = i + 1;
            let fi = fspans.iter().position(|f| f.from <= atoms[i].off && atoms[i].off < f.to);
            if atoms[i].a != A::Note {
                while j < n
                    && atoms[j].run == run
                    && atoms[j].a != A::Note
                    && (ei >= events.len() || atoms[j].off < events[ei].0)
                    && fspans.iter().position(|f| f.from <= atoms[j].off && atoms[j].off < f.to) == fi
                {
                    j += 1;
                }
            }
            let r = &p.runs[run];
            let want = link_of(r);
            if want != link {
                flush(&mut out, &mut cur);
                if link.is_some() {
                    out.push_str("</text:a>");
                }
                if let Some(h) = &want {
                    let _ = write!(out, r#"<text:a xlink:type="simple" xlink:href="{}">"#, esc(h));
                }
                link = want;
            }
            let body = if atoms[i].a == A::Note {
                r.fmt.footnote.clone().map(|f| self.note_xml(&f)).unwrap_or_default()
            } else {
                let piece = text_xml(&atoms[i..j], &literal[i..j]);
                match fi {
                    Some(k) => format!("{}{piece}{}", fspans[k].open, fspans[k].close),
                    None => self.field_wrap(r, piece, &atoms[i..j]),
                }
            };
            let style = self.span_style(r);
            match &mut cur {
                Some((s, b)) if *s == style && atoms[i].a != A::Note => b.push_str(&body),
                _ => {
                    flush(&mut out, &mut cur);
                    cur = Some((style, body));
                }
            }
            i = j;
        }
        flush(&mut out, &mut cur);
        if link.is_some() {
            out.push_str("</text:a>");
        }
        for e in &events[ei..] {
            out.push_str(&e.1);
        }
        out
    }

    /// The fields of a paragraph that are written as ODF fields: a date, a time
    /// (with a number style made from the picture) and an input field. One
    /// whose result is in more than one run, or that nothing can say in ODF,
    /// is left to its shown text
    fn field_spans(&mut self, p: &Paragraph, atoms: &[Atom]) -> Vec<FieldSpan> {
        let mut out = Vec::new();
        for sp in p.field_spans() {
            if sp.depth > 0 || !sp.has_result || sp.from >= sp.to {
                continue;
            }
            let runs: std::collections::BTreeSet<usize> = atoms.iter().filter(|a| a.off >= sp.from && a.off < sp.to).map(|a| a.run).collect();
            if runs.len() != 1 {
                continue;
            }
            let f = kumihan::FieldInstr::parse(&sp.instr);
            let shown = p.text_between(sp.from, sp.to);
            match f.name.as_str() {
                "DATE" | "TIME" => {
                    let time = f.name == "TIME";
                    let Some(pic) = f.arg_of("@") else { continue };
                    if crate::datefmt::style_of("x", pic, time).is_none() {
                        continue;
                    }
                    let (key, pic2) = (format!("number|{time}|{pic}"), pic.to_string());
                    let style = self.raw_auto(key, "N", |name| crate::datefmt::style_of(name, &pic2, time).unwrap_or_default());
                    // A fixed date states its date; one that is not fixed states now
                    let now = kumihan::FieldTime::now();
                    let stamp = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", now.year, now.month, now.day, now.hour, now.minute, now.second);
                    let value = if sp.locked {
                        if time {
                            let Some(t) = crate::datefmt::time_of(pic, &shown) else { continue };
                            format!("{:04}-{:02}-{:02}T{t}", now.year, now.month, now.day)
                        } else {
                            let Some(d) = crate::datefmt::iso_of(pic, &shown) else { continue };
                            format!("{d}T00:00:00")
                        }
                    } else {
                        stamp
                    };
                    let (tag, attr) = if time { ("text:time", "text:time-value") } else { ("text:date", "text:date-value") };
                    out.push(FieldSpan {
                        from: sp.from,
                        to: sp.to,
                        open: format!(r#"<{tag} style:data-style-name="{style}" {attr}="{value}" text:fixed="{}">"#, sp.locked),
                        close: format!("</{tag}>"),
                    });
                }
                "DOCVARIABLE" | "DOCPROPERTY" | "SET" => {
                    let Some((open, close)) = self.variable_tags(&f, Some(&shown)) else { continue };
                    out.push(FieldSpan { from: sp.from, to: sp.to, open, close });
                }
                "FILLIN" => {
                    let prompt = f.args.first().cloned().unwrap_or_default();
                    out.push(FieldSpan {
                        from: sp.from,
                        to: sp.to,
                        open: format!(r#"<text:text-input text:description="{}">"#, esc(&prompt)),
                        close: "</text:text-input>".into(),
                    });
                }
                _ => {}
            }
        }
        out
    }

    /// The element of a variable that is set (`SET`), a variable shown (`DOCVARIABLE`) or a user
    /// field shown (`DOCPROPERTY`), as the reader keeps them (see `Conv::variable`): the opening
    /// and the closing tag. `shown` is the text it shows; a setting that shows nothing is `None`
    fn variable_tags(&mut self, f: &kumihan::FieldInstr, shown: Option<&str>) -> Option<(String, String)> {
        let name = f.args.first()?.clone();
        let kind = f.arg_of("t").unwrap_or("string").to_string();
        let style = match f.arg_of("@") {
            Some(pic) if matches!(kind.as_str(), "date" | "time") => {
                let time = kind == "time";
                crate::datefmt::style_of("x", pic, time)?;
                let (key, pic2) = (format!("number|{time}|{pic}"), pic.to_string());
                let st = self.raw_auto(key, "N", |n| crate::datefmt::style_of(n, &pic2, time).unwrap_or_default());
                format!(r#" style:data-style-name="{st}""#)
            }
            _ => String::new(),
        };
        let name = esc(&name);
        Some(match f.name.as_str() {
            "DOCVARIABLE" => (format!(r#"<text:variable-get text:name="{name}" office:value-type="{}"{style}>"#, esc(&kind)), "</text:variable-get>".into()),
            "DOCPROPERTY" => (format!(r#"<text:user-field-get text:name="{name}"{style}>"#), "</text:user-field-get>".into()),
            _ => {
                let value = f.args.get(1).cloned().unwrap_or_default();
                let display = f.arg_of("d").unwrap_or(if shown.is_some() { "value" } else { "none" });
                let formula = f.arg_of("f").map(|x| format!(r#" text:formula="{}""#, esc(x))).unwrap_or_default();
                (
                    format!(
                        r#"<text:variable-set text:name="{name}" office:value-type="{}" {}="{}"{formula} text:display="{}"{style}>"#,
                        esc(&kind),
                        super::value_attr(&kind),
                        esc(&value),
                        esc(display)
                    ),
                    "</text:variable-set>".into(),
                )
            }
        })
    }

    /// Ruby and cross references wrap the text of their run
    fn field_wrap(&mut self, r: &Run, piece: String, atoms: &[Atom]) -> String {
        if let Some(rb) = &r.fmt.ruby {
            let style = self.auto_style(
                "ruby",
                "Ru",
                None,
                "",
                r#"<style:ruby-properties style:ruby-position="above" style:ruby-align="center"/>"#,
            );
            return format!(
                r#"<text:ruby text:style-name="{}"><text:ruby-base>{piece}</text:ruby-base><text:ruby-text>{}</text:ruby-text></text:ruby>"#,
                esc(&style),
                esc(rb)
            );
        }
        if let Some(f) = &r.fmt.field {
            let shown: String = atoms.iter().filter_map(|a| if let A::Ch(c) = a.a { Some(c) } else { None }).collect();
            return format!(
                r#"<text:bookmark-ref text:reference-format="{}" text:ref-name="{}">{}</text:bookmark-ref>"#,
                if f.page { "page" } else { "text" },
                esc(&f.name),
                esc(&shown)
            );
        }
        if r.fmt.merge.is_some() {
            self.note("差し込みフィールド(odt に書けない。字だけが残る)");
        }
        if r.fmt.sdt.is_some() {
            self.note("記入欄(コンテンツコントロール。odt に書けない。字だけが残る)");
        }
        piece
    }

    /// A footnote or an endnote
    fn note_xml(&mut self, f: &FootnoteRef) -> String {
        let k = usize::from(f.endnote);
        self.note_count[k] += 1;
        let no = self.note_count[k];
        let fmt = if f.endnote { self.doc.endnote_fmt } else { self.doc.footnote_fmt };
        let class = if f.endnote { "endnote" } else { "footnote" };
        let id = format!("{}{}", if f.endnote { "edn" } else { "ftn" }, no);
        let body = match self.footnote(&f.id, f.endnote) {
            Some(n) if !n.paragraphs.is_empty() => {
                let items = super::block::items_of_paras(&n.paragraphs);
                self.items(items, if f.endnote { "Endnote" } else { "Footnote" })
            }
            _ => String::from("<text:p/>"),
        };
        format!(
            r#"<text:note text:id="{id}" text:note-class="{class}"><text:note-citation>{}</text:note-citation><text:note-body>{body}</text:note-body></text:note>"#,
            esc(&fmt.label(no))
        )
    }
}

/// The link a run belongs to
fn link_of(r: &Run) -> Option<String> {
    if let Some(l) = &r.fmt.link {
        return Some(l.clone());
    }
    r.fmt.link_attrs.as_ref().and_then(|a| a.anchor.as_ref()).map(|a| format!("#{a}"))
}

/// The text of some atoms with their tabs, line breaks and spaces
fn text_xml(atoms: &[Atom], literal: &[bool]) -> String {
    let mut s = String::new();
    let mut spaces = 0usize;
    let flush = |s: &mut String, spaces: &mut usize| {
        match *spaces {
            0 => {}
            1 => s.push_str("<text:s/>"),
            n => {
                let _ = write!(s, r#"<text:s text:c="{n}"/>"#);
            }
        }
        *spaces = 0;
    };
    for (k, a) in atoms.iter().enumerate() {
        let A::Ch(c) = a.a else { continue };
        if c == ' ' {
            if literal[k] {
                flush(&mut s, &mut spaces);
                s.push(' ');
            } else {
                spaces += 1;
            }
            continue;
        }
        flush(&mut s, &mut spaces);
        match c {
            '\t' => s.push_str("<text:tab/>"),
            '\n' => s.push_str("<text:line-break/>"),
            c if c == PAGE_MARK => s.push_str(r#"<text:page-number text:select-page="current">1</text:page-number>"#),
            c if c == PAGES_MARK => s.push_str("<text:page-count>1</text:page-count>"),
            '\r' => {}
            c => s.push_str(&esc(&c.to_string())),
        }
    }
    flush(&mut s, &mut spaces);
    s
}

impl W<'_> {
    /// The marks in the line of a paragraph and the byte of the text they
    /// stand at: pictures, bookmarks, the ends of tracked changes
    pub(crate) fn events(&mut self, p: &Paragraph) -> Vec<(usize, String)> {
        let mut ev = Vec::new();
        for img in &p.images {
            if img.off != usize::MAX && img.shape.is_none() {
                if let Some(x) = self.inline_image(img) {
                    ev.push((img.off, x));
                }
            }
        }
        if !p.anchors.is_empty() || p.images.iter().any(|i| i.off == usize::MAX || i.shape.is_some()) {
            let anchored = self.anchored(p);
            ev.extend(anchored);
        }
        ev.extend(self.change_events(p));
        ev.extend(self.bookmark_events(p));
        // A variable that is set and shows nothing stands where it is set
        for sp in p.field_spans() {
            if sp.depth == 0 && (!sp.has_result || sp.from >= sp.to) {
                let f = kumihan::FieldInstr::parse(&sp.instr);
                if f.name == "SET" {
                    if let Some((open, _)) = self.variable_tags(&f, None) {
                        ev.push((sp.from, format!("{}</text:variable-set>", open)));
                    }
                }
            }
        }
        // The comments of the paragraph stand at its start
        for c in &p.comments {
            self.next_comment += 1;
            let mut x = format!(r#"<office:annotation office:name="__Annotation__{}">"#, self.next_comment);
            if !c.author.is_empty() {
                let _ = write!(x, "<dc:creator>{}</dc:creator>", esc(&c.author));
            }
            for line in c.text.split('\n') {
                let _ = write!(x, "<text:p>{}</text:p>", esc(line));
            }
            x.push_str("</office:annotation>");
            ev.push((0, x));
        }
        ev
    }

    /// The marks of the bookmarks. A bookmark that starts and ends in one place
    /// is a `text:bookmark`; one that has only one of its marks is not written
    fn bookmark_events(&mut self, p: &Paragraph) -> Vec<(usize, String)> {
        let len = p.text_len();
        let marks: Vec<&kumihan::BookmarkMark> = p.bookmarks.iter().filter(|m| m.is_bookmark() && self.bookmarks.contains_key(&m.id)).collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < marks.len() {
            let m = marks[i];
            let name = esc(&self.bookmarks[&m.id]);
            let at = m.off.min(len);
            if m.start {
                if let Some(e) = marks.get(i + 1).filter(|e| !e.start && e.id == m.id && e.off == m.off) {
                    let _ = e;
                    out.push((at, format!(r#"<text:bookmark text:name="{name}"/>"#)));
                    i += 2;
                    continue;
                }
                out.push((at, format!(r#"<text:bookmark-start text:name="{name}"/>"#)));
            } else {
                out.push((at, format!(r#"<text:bookmark-end text:name="{name}"/>"#)));
            }
            i += 1;
        }
        out
    }
}

#[allow(dead_code)]
fn _list_kind(_: ListKind) {}
