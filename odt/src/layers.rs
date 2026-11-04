//! Where the properties of an odt's paragraphs and runs live.
//!
//! A named style holds what it states in `StyleInfo::look` and `StyleInfo::para`, with the
//! style it is based on in `based_on`, and the default style in `Document::odf_default`. A
//! paragraph or a run holds only what its own automatic style says over the named styles it
//! stands on; `kumihan::theme::compose` puts the styles under it (style, then paragraph, as for
//! a docx), so an edited style reaches every paragraph that stands on it.
//!
//! What is held in the layers: of a paragraph the alignment, the space above and below, the line
//! height and the indents (the three indents are one group: a paragraph that states one states
//! all, as LibreOffice keeps them in one item); of a run the weight, the slant, the underline,
//! the strike-through, the colour, the size and the face (Western and East Asian apart where the
//! file says them apart). Everything else a paragraph or a run has (tab stops, line breaking
//! rules, borders, the language, the position and the like) is worked out when the file is read,
//! as before, and a style that says it keeps the definition in `StyleInfo::odf`. A paragraph
//! whose named style the file does not define (LibreOffice's built-in ones) holds everything.

use super::*;
use kumihan::{StyleLook, StyleParaLook};

impl Conv {
    /// The look a set of text properties states, for the styles
    pub(crate) fn style_look_of(&self, tp: &Props) -> StyleLook {
        let weight = |k: &str| tp.get(k).map(|v| v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600));
        let slant = |k: &str| tp.get(k).map(|v| v == "italic" || v == "oblique");
        let on = |k: &str| tp.get(k).map(|v| v != "none");
        StyleLook {
            bold: weight("fo:font-weight"),
            bold_asian: weight("style:font-weight-asian"),
            italic: slant("fo:font-style"),
            italic_asian: slant("style:font-style-asian"),
            underline: on("style:text-underline-style"),
            strike: on("style:text-line-through-style"),
            size_pt: tp.get("fo:font-size").and_then(|v| len_pt(v)),
            size_asian_pt: tp.get("style:font-size-asian").and_then(|v| len_pt(v)),
            color: tp.get("fo:color").and_then(|v| color_of(v)),
            font: self.face_raw(tp, true),
            font_latin: self.face_raw(tp, false),
            ..Default::default()
        }
    }

    /// The paragraph look a set of paragraph properties states, for the styles
    pub(crate) fn para_look_of(&self, pp: &Props) -> StyleParaLook {
        let mut l = StyleParaLook {
            align: pp.get("fo:text-align").map(|v| match v.as_str() {
                "center" => Align::Center,
                "end" | "right" => Align::Right,
                "justify" => Align::Justify,
                _ => Align::Left,
            }),
            space_before_pt: pp.get("fo:margin-top").and_then(|v| len_pt(v)),
            space_after_pt: pp.get("fo:margin-bottom").and_then(|v| len_pt(v)),
            left_twips: pp.get("fo:margin-left").and_then(|v| len_twips(v)),
            right_twips: pp.get("fo:margin-right").and_then(|v| len_twips(v)),
            first_line_twips: pp.get("fo:text-indent").and_then(|v| len_twips(v)),
            ..Default::default()
        };
        if let Some(v) = pp.get("fo:line-height") {
            if let Some(pc) = v.strip_suffix('%') {
                l.line_spacing = pc.trim().parse::<f32>().ok().map(|x| x / 100.0);
            } else if let Some(pt) = len_pt(v).filter(|pt| *pt > 0.0) {
                l.line_pt = Some((pt, true));
            }
        } else if let Some(pt) = pp.get("style:line-height-at-least").and_then(|v| len_pt(v)) {
            l.line_pt = Some((pt, false));
        }
        l
    }

    /// What a named style states, in the terms of the model
    pub(crate) fn style_looks(&self, family: &str, name: &str) -> (StyleLook, StyleParaLook) {
        let look = self.style_look_of(&self.st.own_props(family, name, "text"));
        let para = if family == "paragraph" { self.para_look_of(&self.st.own_props(family, name, "para")) } else { StyleParaLook::default() };
        (look, para)
    }

    /// What the default style of paragraphs states
    pub(crate) fn default_looks(&self) -> (StyleLook, StyleParaLook) {
        (self.style_look_of(&self.st.default_props("paragraph", "text")), self.para_look_of(&self.st.default_props("paragraph", "para")))
    }

    /// The named paragraph style a paragraph of this style name stands on, when the model carries
    /// its definition (the file defines it, or it is a built-in style of LibreOffice's that the
    /// file lacks). Not an automatic style
    pub(crate) fn layer_style(&self, sname: &str) -> Option<String> {
        if self.frozen {
            return None;
        }
        let mut named = self.st.named("paragraph", sname);
        // (An automatic style with no named style behind it, and no style at all, stand on
        // Standard)
        if self.st.style("paragraph", &named).is_none_or(|s| s.auto) {
            named = "Standard".to_string();
        }
        // (A file that defines no Standard gets an empty one when it is written, and its paragraphs
        // stand on it as they do on one that is defined)
        match self.st.style("paragraph", &named) {
            // (A built-in style of LibreOffice's that the paragraph uses is carried with the
            // file's styles, as the writer puts it into the file)
            Some(s) if s.builtin => {
                self.pool_used.borrow_mut().insert(named.clone());
                Some(named)
            }
            Some(s) => (!s.auto).then_some(named),
            None => (named == "Standard").then_some(named),
        }
    }

    /// Leave to the styles what a paragraph only has from them. `p` holds what its styles gave
    /// it (read the way it always was); what is left is what the paragraph's own automatic
    /// style states over its named style `named`. `in_list`: the level of a list gives the
    /// indents, which the paragraph keeps. `line_fixed`: the height of the line was set for a
    /// shape in it
    pub(crate) fn unlayer_para(&self, p: &mut Paragraph, sname: &str, named: &str, in_list: bool, line_fixed: bool) {
        let eff = self.st.props("paragraph", sname, "para");
        let base = self.st.props("paragraph", named, "para");
        // (A length that is the same in other units, as 0.5cm and 14.17pt, is the same)
        let own = |k: &str| match (eff.get(k), base.get(k)) {
            (Some(a), Some(b)) if a != b => match (len_pt(a), len_pt(b)) {
                (Some(x), Some(y)) => (x - y).abs() > 0.02,
                _ => true,
            },
            (a, b) => a != b,
        };
        if !own("fo:text-align") {
            p.align = Align::Left;
            p.align_itta = false;
        }
        if !own("fo:margin-top") {
            p.space_before_pt = 0.0;
            p.before_itta = false;
        }
        if !own("fo:margin-bottom") {
            p.space_after_pt = 0.0;
            p.after_itta = false;
        }
        if !line_fixed {
            if own("fo:line-height") || own("style:line-height-at-least") {
                p.line_itta = p.line_spacing <= 0.0 && p.line_pt.is_none();
            } else {
                p.line_spacing = 0.0;
                p.line_pt = None;
            }
        }
        if !in_list && !(own("fo:margin-left") || own("fo:margin-right") || own("fo:text-indent")) {
            p.left_twips = 0;
            p.right_twips = 0;
            p.first_line_twips = 0;
            p.ind_itta = false;
        } else if !in_list {
            p.ind_itta = true;
        }
    }

    /// A run of a piece of text with the properties `look`, for Western or East Asian text. With
    /// `layer` (the text properties of the paragraph's named style) the run keeps only what it
    /// says over that style and its character style
    pub(crate) fn run_from(&self, text: String, look: &Props, asian: bool, layer: Option<&Props>) -> Run {
        let mut fmt = self.char_fmt(look, asian);
        let mut size_pt = self.size_of(look, asian);
        let mut font = self.face(look, asian);
        if let Some(under) = layer {
            let named = match look.get(CHAR_STYLE_KEY) {
                Some(c) => self.look(under, &[self.st.props("text", c, "text")]),
                None => under.clone(),
            };
            let n = self.char_fmt(&named, asian);
            for (mine, theirs, said) in [
                (&mut fmt.bold, n.bold, &mut fmt.itta.bold),
                (&mut fmt.italic, n.italic, &mut fmt.itta.italic),
                (&mut fmt.underline, n.underline, &mut fmt.itta.underline),
                (&mut fmt.strike, n.strike, &mut fmt.itta.strike),
            ] {
                if *mine == theirs {
                    *mine = false;
                } else {
                    *said = true;
                }
            }
            if fmt.color == n.color {
                fmt.color = None;
            } else {
                fmt.itta.color = true;
            }
            if size_pt == self.size_of(&named, asian) {
                size_pt = None;
            }
            // (A face that names no family stays as the empty name, which stops the styles'
            // face; the composition turns it into no face)
            if self.face_raw(look, asian) == self.face_raw(&named, asian) {
                font = None;
            } else if font.is_none() {
                font = self.face_raw(look, asian);
            }
        }
        // (A run on a style that the file does not define holds everything itself)
        fmt.itta.whole = layer.is_none();
        Run { text, size_pt, font, fmt }
    }
}
