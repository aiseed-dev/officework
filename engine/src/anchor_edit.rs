//! Editing the drawings that stand on paragraphs as DrawingML anchors (`wp:anchor`): pictures,
//! text boxes and shapes that were read from a docx or an odt. The anchor is the model of such a
//! drawing, so a move, a new size or a new text is a change of the anchor, and every writer
//! (docx, odt) writes the drawing from it.

use crate::{Block, Document, InlineImage, Paragraph};

const EMU_PER_MM: f32 = 36000.0;

/// Where a drawing stands and what it says
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingInfo {
    /// The place counted from what `relativeFrom` names (the page, the margin, the paragraph),
    /// in mm. An aligned drawing (`wp:align`) has no offset: 0
    pub x_mm: f32,
    pub y_mm: f32,
    pub w_mm: f32,
    pub h_mm: f32,
    /// `picture`, `shape` or `text box`
    pub kind: &'static str,
    /// The text inside it (paragraphs divided by a line feed)
    pub text: String,
}

/// What to change; a field that is `None` stays
#[derive(Debug, Clone, Default)]
pub struct DrawingEdit {
    pub x_mm: Option<f32>,
    pub y_mm: Option<f32>,
    pub w_mm: Option<f32>,
    pub h_mm: Option<f32>,
    pub text: Option<String>,
}

fn attr(s: &str, tag: &str, name: &str) -> Option<String> {
    let i = s.find(tag)?;
    let end = s[i..].find('>')? + i;
    let seg = &s[i..end];
    let k = seg.find(&format!(" {name}=\""))? + name.len() + 3;
    let e = seg[k..].find('"')? + k;
    Some(seg[k..e].to_string())
}

fn inner<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let i = s.find(open)?;
    let from = s[i..].find('>')? + i + 1;
    let to = s[from..].find(close)? + from;
    Some(&s[from..to])
}

fn offset_mm(a: &str, tag: &str, close: &str) -> f32 {
    let Some(body) = inner(a, tag, close) else { return 0.0 };
    inner(body, "<wp:posOffset>", "</wp:posOffset>").and_then(|v| v.trim().parse::<f32>().ok()).map_or(0.0, |v| v / EMU_PER_MM)
}

/// The text of the paragraphs of the first text box of an anchor
fn text_of(a: &str) -> String {
    let Some(i) = a.find("<w:txbxContent>") else { return String::new() };
    let end = a.rfind("</w:txbxContent>").unwrap_or(a.len()).max(i);
    let body = &a[i..end];
    let mut out: Vec<String> = Vec::new();
    for p in body.split("</w:p>") {
        let mut line = String::new();
        let mut rest = p;
        while let Some(k) = rest.find("<w:t") {
            let after = &rest[k + 4..];
            // `<w:t>` or `<w:t xml:space=…>`, not `<w:tab/>` or `<w:tbl>`
            if !(after.starts_with('>') || after.starts_with(' ')) {
                rest = after;
                continue;
            }
            let Some(gt) = after.find('>') else { break };
            let Some(lt) = after[gt..].find("</w:t>") else { break };
            line.push_str(&unescape(&after[gt + 1..gt + lt]));
            rest = &after[gt + lt..];
        }
        if p.contains("<w:p>") || p.contains("<w:p ") || !line.is_empty() {
            out.push(line);
        }
    }
    out.join("\n")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// What an anchor holds, or `None` for a drawing that is not an anchor
pub fn drawing_info(a: &str) -> Option<DrawingInfo> {
    if !a.contains("<wp:anchor") {
        return None;
    }
    let cx: f32 = attr(a, "<wp:extent", "cx")?.parse().ok()?;
    let cy: f32 = attr(a, "<wp:extent", "cy")?.parse().ok()?;
    let kind = if a.contains("<pic:pic") {
        "picture"
    } else if a.contains("<wps:txbx>") {
        "text box"
    } else {
        "shape"
    };
    Some(DrawingInfo {
        x_mm: offset_mm(a, "<wp:positionH", "</wp:positionH>"),
        y_mm: offset_mm(a, "<wp:positionV", "</wp:positionV>"),
        w_mm: cx / EMU_PER_MM,
        h_mm: cy / EMU_PER_MM,
        kind,
        text: text_of(a),
    })
}

fn emu(mm: f32) -> i64 {
    (mm * EMU_PER_MM).round() as i64
}

/// Put a place into the position element of an anchor (an alignment is replaced by the offset)
fn set_place(a: &mut String, tag: &str, close: &str, mm: f32) {
    let Some(i) = a.find(tag) else { return };
    let Some(from) = a[i..].find('>').map(|k| k + i + 1) else { return };
    let Some(to) = a[from..].find(close).map(|k| k + from) else { return };
    a.replace_range(from..to, &format!("<wp:posOffset>{}</wp:posOffset>", emu(mm)));
}

/// Put a size into `wp:extent` and into the `a:ext` of the first `a:xfrm` (the shape itself)
fn set_size(a: &mut String, w: Option<f32>, h: Option<f32>) {
    let cur = |a: &str, tag: &str, name: &str| attr(a, tag, name).unwrap_or_default();
    let (cx, cy) = (cur(a, "<wp:extent", "cx"), cur(a, "<wp:extent", "cy"));
    let (ncx, ncy) = (w.map_or(cx.clone(), |v| emu(v).to_string()), h.map_or(cy.clone(), |v| emu(v).to_string()));
    let old = format!(r#"<wp:extent cx="{cx}" cy="{cy}""#);
    *a = a.replacen(&old, &format!(r#"<wp:extent cx="{ncx}" cy="{ncy}""#), 1);
    if let Some(x) = a.find("<a:xfrm") {
        let tail = &a[x..];
        if let Some(e) = tail.find("<a:ext ") {
            let seg_end = tail[e..].find('>').map_or(tail.len(), |k| e + k);
            let seg = tail[e..seg_end].to_string();
            let (scx, scy) = (attr(&format!("{seg}>"), "<a:ext", "cx").unwrap_or_default(), attr(&format!("{seg}>"), "<a:ext", "cy").unwrap_or_default());
            let new = seg.replacen(&format!(r#"cx="{scx}""#), &format!(r#"cx="{ncx}""#), 1).replacen(&format!(r#"cy="{scy}""#), &format!(r#"cy="{ncy}""#), 1);
            let at = x + e;
            a.replace_range(at..at + seg.len(), &new);
        }
    }
}

fn set_text(a: &mut String, text: &str) {
    // The paragraph and run properties of the first paragraph are kept
    let old = a.find("<w:txbxContent>").and_then(|i| {
        let end = a.rfind("</w:txbxContent>")?;
        Some(a[i + "<w:txbxContent>".len()..end].to_string())
    });
    let part = |tag: &str| old.as_deref().and_then(|o| {
        let s = o.find(&format!("<{tag}>"))?;
        let e = o[s..].find(&format!("</{tag}>"))? + s + tag.len() + 3;
        Some(o[s..e].to_string())
    });
    let (ppr, rpr) = (part("w:pPr").unwrap_or_default(), part("w:rPr").unwrap_or_default());
    let body: String = text
        .split('\n')
        .map(|l| format!(r#"<w:p>{ppr}<w:r>{rpr}<w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, escape(l)))
        .collect();
    if let (Some(i), Some(end)) = (a.find("<w:txbxContent>"), a.rfind("</w:txbxContent>")) {
        a.replace_range(i + "<w:txbxContent>".len()..end, &body);
    } else if let Some(i) = a.find("</wps:spPr>") {
        let at = i + "</wps:spPr>".len();
        a.insert_str(at, &format!("<wps:txbx><w:txbxContent>{body}</w:txbxContent></wps:txbx>"));
    }
}

/// An anchor with the edit made
pub fn edited_anchor(a: &str, e: &DrawingEdit) -> String {
    let mut a = a.to_string();
    if let Some(x) = e.x_mm {
        set_place(&mut a, "<wp:positionH", "</wp:positionH>", x);
    }
    if let Some(y) = e.y_mm {
        set_place(&mut a, "<wp:positionV", "</wp:positionV>", y);
    }
    if e.w_mm.is_some() || e.h_mm.is_some() {
        set_size(&mut a, e.w_mm, e.h_mm);
    }
    if let Some(t) = &e.text {
        set_text(&mut a, t);
    }
    a
}

fn each_para(blocks: &mut [Block], f: &mut dyn FnMut(&mut Paragraph)) {
    for b in blocks {
        match b {
            Block::Para(p) => f(p),
            Block::Table(t) => t.for_each_paragraph_mut(f),
        }
    }
}

impl Paragraph {
    /// Replace an anchor of the paragraph, and the picture that goes with it
    fn replace_anchor(&mut self, at: usize, new: String) {
        let old = std::mem::replace(&mut self.anchors[at], new.clone());
        for i in self.images.iter_mut().filter(|i: &&mut InlineImage| i.shape.as_deref() == Some(old.as_str())) {
            i.shape = Some(new.clone());
        }
    }
}

impl Document {
    /// The drawings that stand on the paragraphs of the body (and of its tables), in the order of
    /// the text
    pub fn drawings(&self) -> Vec<DrawingInfo> {
        let mut out = Vec::new();
        for b in &self.blocks {
            match b {
                Block::Para(p) => out.extend(p.anchors.iter().filter_map(|a| drawing_info(a))),
                Block::Table(t) => {
                    for p in t.all_paragraphs() {
                        out.extend(p.anchors.iter().filter_map(|a| drawing_info(a)));
                    }
                }
            }
        }
        out
    }

    /// Change the `index`-th drawing (see [`Document::drawings`]). False when there is none
    pub fn edit_drawing(&mut self, index: usize, e: &DrawingEdit) -> bool {
        let mut n = 0;
        let mut done = false;
        each_para(&mut self.blocks, &mut |p| {
            for at in 0..p.anchors.len() {
                if drawing_info(&p.anchors[at]).is_none() {
                    continue;
                }
                if n == index {
                    let new = edited_anchor(&p.anchors[at], e);
                    p.replace_anchor(at, new);
                    done = true;
                }
                n += 1;
            }
        });
        done
    }

    /// Delete the `index`-th drawing. False when there is none
    pub fn delete_drawing(&mut self, index: usize) -> bool {
        let mut n = 0;
        let mut done = false;
        each_para(&mut self.blocks, &mut |p| {
            let mut at = 0;
            while at < p.anchors.len() {
                if drawing_info(&p.anchors[at]).is_none() {
                    at += 1;
                    continue;
                }
                if n == index {
                    let old = p.anchors.remove(at);
                    p.images.retain(|i| i.shape.as_deref() != Some(old.as_str()));
                    done = true;
                } else {
                    at += 1;
                }
                n += 1;
            }
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = r#"<w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>360000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:align>top</wp:align></wp:positionV><wp:extent cx="3600000" cy="1800000"/><wp:wrapNone/><wp:docPr id="1" name="s"/><a:graphic><a:graphicData><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3600000" cy="1800000"/></a:xfrm></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>old &amp; text</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#;

    #[test]
    fn an_anchor_is_read_and_edited() {
        let i = drawing_info(A).expect("info");
        assert_eq!((i.x_mm, i.y_mm, i.w_mm, i.h_mm), (10.0, 0.0, 100.0, 50.0));
        assert_eq!((i.kind, i.text.as_str()), ("text box", "old & text"));
        let b = edited_anchor(A, &DrawingEdit { x_mm: Some(20.0), y_mm: Some(5.0), w_mm: Some(60.0), h_mm: None, text: Some("new <1>".into()) });
        let j = drawing_info(&b).expect("info");
        assert_eq!((j.x_mm, j.y_mm, j.w_mm, j.h_mm), (20.0, 5.0, 60.0, 50.0));
        assert_eq!(j.text, "new <1>");
        assert!(b.contains(r#"<a:ext cx="2160000" cy="1800000"/>"#) && b.contains("<w:b/>"), "{b}");
    }
}
