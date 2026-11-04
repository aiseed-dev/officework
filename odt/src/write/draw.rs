//! Pictures and frames (`draw:frame`, ODF 1.3, 10.4.2).

use std::fmt::Write as _;
use std::sync::Arc;

use kumihan::{InlineImage, Paragraph};

use crate::anchor;
use crate::xml::Node;

use super::{esc, mm, pt, W};

/// The media type of a picture, from its first bytes
fn media_type(b: &[u8]) -> (&'static str, &'static str) {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        ("png", "image/png")
    } else if b.starts_with(&[0xFF, 0xD8]) {
        ("jpg", "image/jpeg")
    } else if b.starts_with(b"GIF8") {
        ("gif", "image/gif")
    } else if b.starts_with(b"BM") {
        ("bmp", "image/bmp")
    } else if b.starts_with(b"<svg") || b.starts_with(b"<?xml") {
        ("svg", "image/svg+xml")
    } else if b.starts_with(&[b'I', b'I', 0x2A, 0x00]) || b.starts_with(&[b'M', b'M', 0x00, 0x2A]) {
        ("tif", "image/tiff")
    } else {
        ("png", "image/png")
    }
}

impl W<'_> {
    /// The path of a picture in the package, added when it is new
    pub(crate) fn picture(&mut self, bytes: &Arc<Vec<u8>>) -> String {
        if let Some((p, _, _)) = self.pictures.iter().find(|(_, b, _)| Arc::ptr_eq(b, bytes) || **b == **bytes) {
            return p.clone();
        }
        let (ext, mime) = media_type(bytes);
        // The name comes from the content, as LibreOffice names a picture, so that two documents
        // never use one name for two pictures
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &byte in bytes.iter() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        let path = format!("Pictures/{h:016X}{:08X}.{ext}", bytes.len() as u32);
        self.pictures.push((path.clone(), bytes.clone(), mime));
        path
    }

    /// A picture that stands in the line
    pub(crate) fn inline_image(&mut self, img: &InlineImage) -> Option<String> {
        if img.bytes.is_empty() {
            self.note("図形(odt に書けない種類。保存で失われる)");
            return None;
        }
        let path = self.picture(&img.bytes);
        let style = self.auto_style(
            "graphic",
            "fr",
            Some("Graphics"),
            "",
            r#"<style:graphic-properties style:vertical-pos="top" style:vertical-rel="baseline"/>"#,
        );
        self.next_frame += 1;
        let mut x = format!(
            r#"<draw:frame draw:style-name="{style}" draw:name="Image{}" text:anchor-type="as-char" svg:width="{}" svg:height="{}" draw:z-index="0">"#,
            self.next_frame,
            mm(img.w_mm),
            mm(img.h_mm)
        );
        let _ = write!(x, r#"<draw:image xlink:href="{path}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#);
        if let Some(t) = &img.tex {
            let _ = write!(x, "<svg:desc>{}</svg:desc>", esc(t));
        }
        x.push_str("</draw:frame>");
        Some(x)
    }

    /// Pictures, frames and shapes that the page layout places (the model
    /// holds them as DrawingML anchors, the form the page layout takes
    /// them in). They stand at the start of the paragraph they are anchored to
    pub(crate) fn anchored(&mut self, p: &Paragraph) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        // The groups being written, the outer one first: the id of the group, what the file said
        // of it and the shapes (and groups) written in it so far
        let mut open: Vec<(String, Node, Vec<String>)> = Vec::new();
        for a in &p.anchors {
            if !a.contains("<wp:anchor") {
                // An inline drawing is a picture in the line, written with the
                // pictures; anything else is not drawing
                if !a.contains("<wp:inline") {
                    self.note("図形・枠・画像(odt に書けない種類。保存で失われる)");
                }
                continue;
            }
            let chain: Vec<(String, Node)> = anchor::note_of(a)
                .map(|n| n.nodes().filter(|k| k.name == "group").filter_map(|g| Some((g.attr("id")?.to_string(), g.child("grp")?.clone()))).collect())
                .unwrap_or_default();
            match self.anchor_xml(a, p) {
                Some(x) => {
                    // Close the groups this shape is not in, then open the ones it is in
                    let keep = open.iter().zip(&chain).take_while(|(o, c)| o.0 == c.0).count();
                    self.close_groups(&mut open, keep, &mut out);
                    for (id, g) in chain.into_iter().skip(keep) {
                        open.push((id, g, Vec::new()));
                    }
                    match open.last_mut() {
                        Some(o) => o.2.push(x),
                        None => out.push((0, x)),
                    }
                }
                None => self.note("図形・枠・画像(odt に書けない種類。保存で失われる)"),
            }
        }
        self.close_groups(&mut open, 0, &mut out);
        out
    }

    /// Close the innermost groups until `keep` are left open. A group goes into the group
    /// around it, or into the paragraph
    fn close_groups(&mut self, open: &mut Vec<(String, Node, Vec<String>)>, keep: usize, out: &mut Vec<(usize, String)>) {
        while open.len() > keep {
            let (_, g, shapes) = open.pop().expect("open");
            let x = self.group_xml(&g, &shapes, !open.is_empty());
            match open.last_mut() {
                Some(o) => o.2.push(x),
                None => out.push((0, x)),
            }
        }
    }

    /// A group of shapes (`draw:g`), with the style and the attributes the file gave it
    fn group_xml(&mut self, g: &Node, shapes: &[String], in_group: bool) -> String {
        let style = self.graphic_style_for(g.child("gp"), in_group, g.attr("parent"));
        let mut x = format!(r#"<draw:g draw:style-name="{style}""#);
        for (k, v) in g.attrs.iter().filter(|(k, _)| !matches!(k.as_str(), "element" | "parent")) {
            let _ = write!(x, r#" {k}="{}""#, esc(v));
        }
        x.push('>');
        for c in g.nodes().filter(|c| matches!(c.name.as_str(), "svg:title" | "svg:desc")) {
            x.push_str(&c.to_xml());
        }
        for s in shapes {
            x.push_str(s);
        }
        x.push_str("</draw:g>");
        x
    }

    /// The automatic graphic style of the properties a note holds
    fn graphic_style_for(&mut self, gp: Option<&Node>, in_group: bool, parent: Option<&str>) -> String {
        let mut props = String::from("<style:graphic-properties");
        // The children of the properties (the theme colours of LibreOffice, `loext:*-complex-color`)
        // are held as attributes named `#child:` and the element, which hold the element as text
        let mut kids = String::new();
        if let Some(gp) = gp {
            for (k, v) in &gp.attrs {
                if k.starts_with(crate::styles::CHILD_PREFIX) {
                    kids.push_str(v);
                    continue;
                }
                if in_group && (k.starts_with("style:wrap") || k.starts_with("style:number-wrapped") || k.starts_with("style:horizontal-") || k.starts_with("style:vertical-")) {
                    continue;
                }
                // The default style of the file gives every style a place and an anchor, which
                // the element says for itself
                if matches!(k.as_str(), "svg:x" | "svg:y" | "text:anchor-type") {
                    continue;
                }
                let _ = write!(props, r#" {k}="{}""#, esc(v));
            }
        }
        if kids.is_empty() {
            props.push_str("/>");
        } else {
            let _ = write!(props, ">{kids}</style:graphic-properties>");
        }
        // The properties are the whole of what the file said (its named styles folded in). The
        // parent is the one the file named, or none: LibreOffice then stands the style on the
        // default style of shapes, as it did in the file (a shape on `Graphics` shows no text,
        // checked with LibreOffice 25.2)
        self.auto_style("graphic", "gr", parent, "", &props)
    }

    /// A shape that was read from an odt, written as the file had it: the element, its
    /// attributes, its graphic style, its geometry. Its text, and everything that was edited
    /// after the file was read (see [`edits`]), come from the model
    fn odf_shape(&mut self, a: &str, note: &Node) -> Option<String> {
        let mut text = String::new();
        if let Some(t) = between(a, "<w:txbxContent>", "</w:txbxContent>") {
            let xml = format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{t}</w:body></w:document>"#
            );
            let (d, _) = ooxml::parse_document_xml(&xml);
            let items = super::block::items_of_blocks(&d.blocks);
            text = self.items(items, "Standard");
        }
        self.odf_element(a, note, &text, "")
    }

    /// The element of a note with its style and attributes. `a` is the anchor of the model, whose
    /// edits win over the note. `body` is what stands after the title and the description of the
    /// shape (its text, its picture), `tail` after the rest
    fn odf_element(&mut self, a: &str, note: &Node, body: &str, tail: &str) -> Option<String> {
        let element = note.attr("element")?;
        // A shape in a group has no place of its own: the group is anchored, and how the text goes
        // round is the group's. What a named style gave it is not written, or LibreOffice makes
        // the text go round the shape (the page of c48edb3f got a second page)
        let in_group = note.child("group").is_some();
        let (attrs, gp) = edits(a, note, element);
        let style = self.graphic_style_for(gp.as_ref(), in_group, note.attr("parent"));
        self.next_frame += 1;
        let mut x = format!("<{element} draw:style-name=\"{style}\"");
        let mut done: Vec<&str> = Vec::new();
        for (k, v) in note.attrs.iter().filter(|(k, _)| !matches!(k.as_str(), "element" | "parent")) {
            match attrs.iter().find(|(e, _)| e == k) {
                Some((_, nv)) => {
                    let _ = write!(x, r#" {k}="{}""#, esc(nv));
                    done.push(k);
                }
                None => {
                    let _ = write!(x, r#" {k}="{}""#, esc(v));
                }
            }
        }
        for (k, v) in attrs.iter().filter(|(k, _)| !done.contains(&k.as_str()) && note.attr(k).is_none()) {
            let _ = write!(x, r#" {k}="{}""#, esc(v));
        }
        x.push('>');
        let kids: Vec<&Node> = note.nodes().filter(|c| !matches!(c.name.as_str(), "gp" | "group" | "orig")).collect();
        // A picture is followed by its title; a shape has the title first, then the text, then
        // the geometry
        let picture = element == "draw:frame";
        if picture {
            x.push_str(body);
        }
        for c in kids.iter().filter(|c| matches!(c.name.as_str(), "svg:title" | "svg:desc")) {
            x.push_str(&c.to_xml());
        }
        if !picture {
            x.push_str(body);
        }
        for c in kids.iter().filter(|c| !matches!(c.name.as_str(), "svg:title" | "svg:desc")) {
            x.push_str(&c.to_xml());
        }
        x.push_str(tail);
        let _ = write!(x, "</{element}>");
        Some(x)
    }

    fn anchor_xml(&mut self, a: &str, p: &Paragraph) -> Option<String> {
        if let Some(note) = anchor::note_of(a).filter(|n| n.name == "shape") {
            if note.attr("element") == Some("draw:frame") {
                let img = p.images.iter().find(|i| i.shape.as_deref() == Some(a))?;
                let path = self.picture(&img.bytes.clone());
                return self.odf_element(a, &note, &format!(r#"<draw:image xlink:href="{path}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#), "");
            }
            return self.odf_shape(a, &note);
        }
        let g = Anchor::of(a)?;
        // What it holds
        let bytes = if a.contains("<pic:pic") {
            let img = p.images.iter().find(|i| i.shape.as_deref() == Some(a)).or_else(|| p.images.iter().find(|i| i.off == usize::MAX && !i.bytes.is_empty()))?;
            Some(img.bytes.clone())
        } else {
            None
        };
        if bytes.is_none() && !a.contains("<wps:wsp") {
            return None;
        }
        self.next_frame += 1;
        let name = format!("{}{}", if bytes.is_some() { "Image" } else { "Shape" }, self.next_frame);
        // The graphic style: where it stands, how the text goes round it, its fill and line
        let mut gp = String::new();
        let _ = write!(
            gp,
            r#" style:wrap="{}" style:run-through="{}" style:horizontal-pos="{}" style:horizontal-rel="{}" style:vertical-pos="{}" style:vertical-rel="{}""#,
            g.wrap,
            if g.behind { "background" } else { "foreground" },
            g.hpos,
            g.hrel,
            g.vpos,
            g.vrel
        );
        let sp = between(a, "<wps:spPr", "</wps:spPr>").unwrap_or("");
        let shape = Shape::of(a, sp);
        // A rectangle with text is a text box, a frame: LibreOffice gives a frame its fill as
        // `fo:background-color` and its line as `fo:border`; any other shape has `draw:fill`
        // and `draw:stroke`
        let is_box = a.contains("<wps:txbx>") && shape.prst == "rect";
        if bytes.is_none() {
            if is_box {
                if let Some(c) = &shape.fill {
                    let _ = write!(gp, r##" fo:background-color="#{c}""##);
                }
                match &shape.line {
                    Some((c, w)) => {
                        let _ = write!(gp, r##" fo:border="{} solid #{c}""##, pt(*w));
                    }
                    None => gp.push_str(r#" fo:border="none""#),
                }
            } else {
                match &shape.fill {
                    Some(c) => {
                        let _ = write!(gp, r##" draw:fill="solid" draw:fill-color="#{c}""##);
                    }
                    None => gp.push_str(r#" draw:fill="none""#),
                }
                match &shape.line {
                    Some((c, w)) => {
                        let _ = write!(gp, r##" draw:stroke="solid" svg:stroke-color="#{c}" svg:stroke-width="{}""##, pt(*w));
                    }
                    None => gp.push_str(r#" draw:stroke="none""#),
                }
            }
            let [l, t, r, b] = shape.inset;
            let _ = write!(
                gp,
                r#" fo:padding-left="{}" fo:padding-top="{}" fo:padding-right="{}" fo:padding-bottom="{}" draw:textarea-vertical-align="{}""#,
                mm(l),
                mm(t),
                mm(r),
                mm(b),
                match shape.anchor.as_str() {
                    "ctr" => "middle",
                    "b" => "bottom",
                    _ => "top",
                }
            );
        }
        let style = self.auto_style("graphic", "gr", Some("Graphics"), "", &format!("<style:graphic-properties{gp}/>"));
        let pos = format!(
            r#" text:anchor-type="paragraph" svg:x="{}" svg:y="{}" svg:width="{}" svg:height="{}" draw:z-index="{}""#,
            mm(g.x_mm),
            mm(g.y_mm),
            mm(g.w_mm),
            mm(g.h_mm),
            g.z
        );
        if let Some(b) = bytes {
            let path = self.picture(&b);
            return Some(format!(
                r#"<draw:frame draw:style-name="{style}" draw:name="{name}"{pos}><draw:image xlink:href="{path}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>"#
            ));
        }
        // The text inside
        let text = between(a, "<w:txbxContent>", "</w:txbxContent>").map(|t| {
            let xml = format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{t}</w:body></w:document>"#
            );
            let (d, _) = ooxml::parse_document_xml(&xml);
            let items = super::block::items_of_blocks(&d.blocks);
            self.items(items, "Standard")
        });
        // A text box that is only a box with text is a frame with a text box; any other
        // shape is a custom shape (which holds its text itself)
        if is_box && text.is_some() {
            let body = text.unwrap_or_default();
            return Some(format!(
                r#"<draw:frame draw:style-name="{style}" draw:name="{name}"{pos}><draw:text-box fo:min-height="{}">{body}</draw:text-box></draw:frame>"#,
                mm(g.h_mm)
            ));
        }
        if shape.prst == "line" {
            let (x2, y2) = (g.x_mm + g.w_mm, if shape.flip_v { g.y_mm } else { g.y_mm + g.h_mm });
            let y1 = if shape.flip_v { g.y_mm + g.h_mm } else { g.y_mm };
            return Some(format!(
                r#"<draw:line draw:style-name="{style}" draw:name="{name}" text:anchor-type="paragraph" svg:x1="{}" svg:y1="{}" svg:x2="{}" svg:y2="{}" draw:z-index="{}"><text:p/></draw:line>"#,
                mm(g.x_mm),
                mm(y1),
                mm(x2),
                mm(y2),
                g.z
            ));
        }
        let body = text.unwrap_or_default();
        Some(format!(
            r#"<draw:custom-shape draw:style-name="{style}" draw:name="{name}"{pos}>{body}<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="{}"/></draw:custom-shape>"#,
            draw_type(&shape.prst)
        ))
    }
}

/// The height in pt a paragraph gets from the shapes that stand in its line (`as-char`): the
/// reader gives the paragraph that height as a line height of its own, to show what LibreOffice
/// sets by itself. The writer leaves it out, or the line becomes higher than the file's
pub(crate) fn in_line_shape_pt(p: &Paragraph) -> Option<f32> {
    let mut h: Option<f32> = None;
    for a in &p.anchors {
        let in_line = anchor::note_of(a).is_some_and(|n| n.name == "shape" && n.attr("text:anchor-type") == Some("as-char") && n.child("group").is_none());
        if let (true, Some(g)) = (in_line, Anchor::of(a)) {
            h = Some(h.unwrap_or(0.0).max((g.y_mm.max(0.0) + g.h_mm) * 72.0 / 25.4));
        }
    }
    h
}

/// What the model says differently from the note of a shape. The note holds the anchor as the
/// reader made it (`orig`); a property of the anchor of the model that differs from it was edited
/// since (moved, resized, put in front, filled again) and is written from the model. The result
/// is the attributes of the element and the graphic properties of its style, with those changes
fn edits(a: &str, note: &Node, element: &str) -> (Vec<(String, String)>, Option<Node>) {
    let mut gp = note.child("gp").cloned();
    let mut attrs: Vec<(String, String)> = Vec::new();
    let Some(orig) = note.child("orig").and_then(|o| o.attr("xml")) else { return (attrs, gp) };
    let (Some(cur), Some(old)) = (Anchor::of(a), Anchor::of(orig)) else { return (attrs, gp) };
    let ne = |x: f32, y: f32| (x - y).abs() > 0.005;
    let set = |gp: &mut Option<Node>, k: &str, v: Option<String>| {
        let g = gp.get_or_insert_with(|| Node { name: "gp".into(), ..Default::default() });
        g.attrs.retain(|(n, _)| n != k);
        if let Some(v) = v {
            g.attrs.push((k.to_string(), v));
        }
    };
    let (shape_now, shape_old) = (Shape::of(a, between(a, "<wps:spPr", "</wps:spPr>").unwrap_or("")), Shape::of(orig, between(orig, "<wps:spPr", "</wps:spPr>").unwrap_or("")));
    if element == "draw:line" {
        if ne(cur.x_mm, old.x_mm) || ne(cur.y_mm, old.y_mm) || ne(cur.w_mm, old.w_mm) || ne(cur.h_mm, old.h_mm) || shape_now.flip_v != shape_old.flip_v {
            let (y1, y2) = if shape_now.flip_v { (cur.y_mm + cur.h_mm, cur.y_mm) } else { (cur.y_mm, cur.y_mm + cur.h_mm) };
            attrs.push(("svg:x1".into(), mm(cur.x_mm)));
            attrs.push(("svg:y1".into(), mm(y1)));
            attrs.push(("svg:x2".into(), mm(cur.x_mm + cur.w_mm)));
            attrs.push(("svg:y2".into(), mm(y2)));
        }
    } else {
        if ne(cur.x_mm, old.x_mm) {
            attrs.push(("svg:x".into(), mm(cur.x_mm)));
        }
        if ne(cur.y_mm, old.y_mm) {
            attrs.push(("svg:y".into(), mm(cur.y_mm)));
        }
        if ne(cur.w_mm, old.w_mm) {
            attrs.push(("svg:width".into(), mm(cur.w_mm)));
        }
        if ne(cur.h_mm, old.h_mm) {
            attrs.push(("svg:height".into(), mm(cur.h_mm)));
        }
    }
    if cur.z != old.z {
        attrs.push(("draw:z-index".into(), cur.z.to_string()));
    }
    // (A shape in a group states none of these: the group does)
    for (key, now, was) in [
        ("style:horizontal-pos", cur.hpos.as_str(), old.hpos.as_str()),
        ("style:horizontal-rel", cur.hrel, old.hrel),
        ("style:vertical-pos", cur.vpos.as_str(), old.vpos.as_str()),
        ("style:vertical-rel", cur.vrel, old.vrel),
        ("style:wrap", cur.wrap, old.wrap),
    ] {
        if now != was {
            set(&mut gp, key, Some(now.to_string()));
        }
    }
    if cur.behind != old.behind {
        set(&mut gp, "style:run-through", Some(if cur.behind { "background" } else { "foreground" }.into()));
    }
    // The fill, the line and the room inside are those of a shape drawn by wps
    if a.contains("<wps:wsp") && orig.contains("<wps:wsp") {
        if shape_now.fill != shape_old.fill {
            match &shape_now.fill {
                Some(c) => {
                    set(&mut gp, "draw:fill", Some("solid".into()));
                    set(&mut gp, "draw:fill-color", Some(format!("#{c}")));
                }
                None => set(&mut gp, "draw:fill", Some("none".into())),
            }
            drop_colour_child(&mut gp, "fill-complex-color");
        }
        let same_line = match (&shape_now.line, &shape_old.line) {
            (Some(x), Some(y)) => x.0 == y.0 && !ne(x.1, y.1),
            (None, None) => true,
            _ => false,
        };
        if !same_line {
            match &shape_now.line {
                Some((c, w)) => {
                    set(&mut gp, "draw:stroke", Some("solid".into()));
                    set(&mut gp, "svg:stroke-color", Some(format!("#{c}")));
                    set(&mut gp, "svg:stroke-width", Some(pt(*w)));
                }
                None => set(&mut gp, "draw:stroke", Some("none".into())),
            }
            drop_colour_child(&mut gp, "stroke-complex-color");
        }
        if shape_now.inset.iter().zip(&shape_old.inset).any(|(x, y)| ne(*x, *y)) {
            for (side, v) in ["left", "top", "right", "bottom"].iter().zip(shape_now.inset) {
                set(&mut gp, &format!("fo:padding-{side}"), Some(mm(v)));
            }
            set(&mut gp, "fo:padding", None);
        }
        if shape_now.anchor != shape_old.anchor {
            let v = match shape_now.anchor.as_str() {
                "ctr" => "middle",
                "b" => "bottom",
                _ => "top",
            };
            set(&mut gp, "draw:textarea-vertical-align", Some(v.into()));
        }
    }
    (attrs, gp)
}

/// A theme colour of the style (`loext:fill-complex-color`) would win over the colour that was set
fn drop_colour_child(gp: &mut Option<Node>, name: &str) {
    if let Some(g) = gp {
        g.attrs.retain(|(k, _)| !(k.starts_with(crate::styles::CHILD_PREFIX) && k.contains(name)));
    }
}

/// The text between two markers. A pair inside the first one (a text box in a cell of the table
/// that fills a text box) belongs to the first one, so the closing marker is the one that
/// balances the opening marker
fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let i = s.find(open)?;
    let from = s[i..].find('>')? + i + 1;
    let mut depth = 1usize;
    let mut at = from;
    loop {
        let next_close = s[at..].find(close)? + at;
        match s[at..next_close].find(open) {
            Some(k) => {
                depth += 1;
                at = at + k + open.len();
            }
            None => {
                depth -= 1;
                if depth == 0 {
                    return Some(&s[from..next_close]);
                }
                at = next_close + close.len();
            }
        }
    }
}

/// The value of an attribute of the first element of this name
fn attr_of(s: &str, tag: &str, name: &str) -> Option<String> {
    let i = s.find(tag)?;
    let end = s[i..].find('>')? + i;
    let seg = &s[i..end];
    let k = seg.find(&format!(" {name}=\""))? + name.len() + 3;
    let e = seg[k..].find('"')? + k;
    Some(seg[k..e].to_string())
}

fn emu_mm(s: &str) -> f32 {
    s.trim().parse::<f32>().map_or(0.0, |v| v / 36000.0)
}

/// Where a DrawingML anchor puts a drawing, as ODF says it
struct Anchor {
    x_mm: f32,
    y_mm: f32,
    w_mm: f32,
    h_mm: f32,
    hpos: String,
    hrel: &'static str,
    vpos: String,
    vrel: &'static str,
    wrap: &'static str,
    behind: bool,
    z: i32,
}

impl Anchor {
    fn of(a: &str) -> Option<Anchor> {
        let w_mm = emu_mm(&attr_of(a, "<wp:extent", "cx")?);
        let h_mm = emu_mm(&attr_of(a, "<wp:extent", "cy")?);
        let place = |tag: &str, close: &str| -> (String, f32, String) {
            let from = attr_of(a, tag, "relativeFrom").unwrap_or_default();
            let body = between(a, tag, close).unwrap_or("");
            let off = between(body, "<wp:posOffset>", "</wp:posOffset>").map_or(0.0, emu_mm);
            let align = between(body, "<wp:align>", "</wp:align>").unwrap_or("").trim().to_string();
            (from, off, align)
        };
        let (hf, hx, ha) = place("<wp:positionH", "</wp:positionH>");
        let (vf, vy, va) = place("<wp:positionV", "</wp:positionV>");
        let hrel = match hf.as_str() {
            "page" => "page",
            "margin" => "page-content",
            "leftMargin" => "page-start-margin",
            "rightMargin" => "page-end-margin",
            "character" => "char",
            _ => "paragraph",
        };
        let vrel = match vf.as_str() {
            "page" => "page",
            "margin" => "page-content",
            "line" => "line",
            _ => "paragraph",
        };
        let hpos = match ha.as_str() {
            "left" | "center" | "right" | "inside" | "outside" => ha.clone(),
            _ => "from-left".into(),
        };
        let vpos = match va.as_str() {
            "top" | "bottom" | "inside" | "outside" => va.clone(),
            "center" => "middle".into(),
            _ => "from-top".into(),
        };
        let wrap = if a.contains("<wp:wrapTopAndBottom") {
            "none"
        } else if a.contains("<wp:wrapSquare") || a.contains("<wp:wrapTight") || a.contains("<wp:wrapThrough") {
            match attr_of(a, "<wp:wrap", "wrapText").as_deref() {
                Some("left") => "left",
                Some("right") => "right",
                _ => "parallel",
            }
        } else {
            "run-through"
        };
        let z = attr_of(a, "<wp:anchor", "relativeHeight").and_then(|v| v.parse::<i64>().ok()).map_or(0, |v| (v - 251_658_240).clamp(0, i64::from(i32::MAX)) as i32);
        Some(Anchor {
            x_mm: if hpos == "from-left" { hx } else { 0.0 },
            y_mm: if vpos == "from-top" { vy } else { 0.0 },
            w_mm,
            h_mm,
            hpos,
            hrel,
            vpos,
            vrel,
            wrap,
            behind: attr_of(a, "<wp:anchor", "behindDoc").as_deref() == Some("1"),
            z,
        })
    }
}

/// The geometry, fill and line of a `wps:wsp`
struct Shape {
    prst: String,
    fill: Option<String>,
    line: Option<(String, f32)>,
    inset: [f32; 4],
    anchor: String,
    flip_v: bool,
}

impl Shape {
    fn of(a: &str, sp: &str) -> Shape {
        let prst = attr_of(sp, "<a:prstGeom", "prst").unwrap_or_else(|| "rect".into());
        // The fill is what stands before the line
        let before_ln = sp.split("<a:ln").next().unwrap_or("");
        let fill = between(before_ln, "<a:solidFill>", "</a:solidFill>")
            .and_then(|f| attr_of(f, "<a:srgbClr", "val"))
            .map(|c| c.to_ascii_lowercase());
        let line = sp.find("<a:ln").and_then(|i| {
            let seg = &sp[i..];
            let seg = &seg[..seg.find("</a:ln>").unwrap_or(seg.len())];
            if seg.contains("<a:noFill") {
                return None;
            }
            let c = attr_of(seg, "<a:srgbClr", "val")?.to_ascii_lowercase();
            let w = attr_of(seg, "<a:ln", "w").and_then(|v| v.parse::<f32>().ok()).map_or(0.75, |v| v / 12700.0);
            Some((c, w))
        });
        // The body properties of the shape itself come after its text; the text can hold shapes
        // with body properties of their own
        let a = match between(a, "<w:txbxContent>", "</w:txbxContent>") {
            Some(t) => &a[(t.as_ptr() as usize - a.as_ptr() as usize) + t.len()..],
            None => a,
        };
        let ins = |n: &str| attr_of(a, "<wps:bodyPr", n).map_or(0.0, |v| emu_mm(&v));
        Shape {
            prst,
            fill,
            line,
            inset: [ins("lIns"), ins("tIns"), ins("rIns"), ins("bIns")],
            anchor: attr_of(a, "<wps:bodyPr", "anchor").unwrap_or_else(|| "t".into()),
            flip_v: attr_of(sp, "<a:xfrm", "flipV").as_deref() == Some("1"),
        }
    }
}

/// The ODF type of a DrawingML preset geometry
fn draw_type(prst: &str) -> &'static str {
    match prst {
        "ellipse" => "ellipse",
        "roundRect" => "round-rectangle",
        "diamond" => "diamond",
        "triangle" => "isosceles-triangle",
        "rtTriangle" => "right-triangle",
        "parallelogram" => "parallelogram",
        "trapezoid" => "trapezoid",
        "hexagon" => "hexagon",
        "octagon" => "octagon",
        "pentagon" => "pentagon",
        "star4" => "star4",
        "star5" => "star5",
        "heart" => "heart",
        "cloud" => "cloud",
        "can" => "can",
        "cube" => "cube",
        "rightArrow" => "right-arrow",
        "leftArrow" => "left-arrow",
        "upArrow" => "up-arrow",
        "downArrow" => "down-arrow",
        "chevron" => "chevron",
        _ => "rectangle",
    }
}
