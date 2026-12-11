//! Text art (WordArt) that Word saves as a VML shape: a `v:shape` with a `v:textpath` in a
//! `w:pict`. Nothing is warped here. The owner's rule is that text art is drawn as plain
//! letters, fitted to the box on one line by the shared rule `book::fontwork_size_pt`.
//!
//! [`vml_text_art`] makes a display copy: a `wp:anchor` with a rectangle that has no fill and
//! no line and holds the text as one paragraph, so the code that draws DrawingML shapes draws
//! it on screen and on paper alike. The `w:pict` itself is never changed; a save writes it back
//! as it was.
//!
//! Elements and attributes (ECMA-376 Part 4, 19.1.2.19 `shape`, 19.1.2.23 `textpath`):
//! `style` of the shape (`margin-left`, `margin-top`, `width`, `height`,
//! `mso-position-horizontal`, `mso-position-horizontal-relative`, `mso-position-vertical`,
//! `mso-position-vertical-relative`), `stroked`, `strokecolor`, `fillcolor`, and of the text
//! path `string` and `style` (`font-family`, `font-weight`, `font-style`).

fn attr<'a>(head: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!(" {key}=\"");
    let i = head.find(&pat)? + pat.len();
    Some(&head[i..i + head[i..].find('"')?])
}

/// `name:value` of a CSS style string
fn css<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    style.split(';').find_map(|d| {
        let (k, v) = d.split_once(':')?;
        (k.trim() == name).then_some(v.trim())
    })
}

/// A CSS length in points. A number without a unit is in pixels (19.1.2.19 `style`)
fn pt_of(v: &str) -> Option<f64> {
    let v = v.trim();
    let n: String = v.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
    let x: f64 = n.parse().ok()?;
    Some(match v[n.len()..].trim() {
        "pt" => x,
        "in" => x * 72.0,
        "cm" => x * 72.0 / 2.54,
        "mm" => x * 72.0 / 25.4,
        "pc" => x * 12.0,
        "" | "px" => x * 0.75,
        _ => return None,
    })
}

/// A VML colour as RRGGBB: `#rrggbb`, `#rgb` or a basic name, with an optional trailing
/// `[mode]` that is ignored
fn colour(v: &str) -> Option<String> {
    let v = v.split_whitespace().next()?.trim_start_matches('#').to_ascii_lowercase();
    let named = match v.as_str() {
        "black" => "000000",
        "white" => "FFFFFF",
        "red" => "FF0000",
        "green" => "008000",
        "blue" => "0000FF",
        "yellow" => "FFFF00",
        "gray" | "grey" => "808080",
        "silver" => "C0C0C0",
        "navy" => "000080",
        "orange" => "FFA500",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    let hex = |s: &str| s.chars().all(|c| c.is_ascii_hexdigit());
    match v.len() {
        6 if hex(&v) => Some(v.to_ascii_uppercase()),
        3 if hex(&v) => Some(v.chars().flat_map(|c| [c, c]).collect::<String>().to_ascii_uppercase()),
        _ => None,
    }
}

/// The display copy of the text art in `raw` (a `w:pict` holding a `v:shape` with a
/// `v:textpath`), as a `w:drawing` with a `wp:anchor`. `None` for any other drawing, for a
/// shape that is not placed (no `position:absolute`) and for one without a size
pub fn vml_text_art(raw: &str) -> Option<String> {
    let s = raw.find("<v:shape ")?;
    let head = &raw[s..s + raw[s..].find('>')?];
    // the text path of the shape itself; the shape type before it has one without a string
    let tp = s + raw[s..].find("<v:textpath ")?;
    let tp_head = &raw[tp..tp + raw[tp..].find('>')?];
    let text = attr(tp_head, "string").filter(|t| !t.is_empty())?;
    let style = attr(head, "style")?;
    if css(style, "position") != Some("absolute") {
        return None;
    }
    let (w, h) = (pt_of(css(style, "width")?)?, pt_of(css(style, "height")?)?);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let tstyle = attr(tp_head, "style").unwrap_or("").replace("&quot;", "");
    let face = css(&tstyle, "font-family").map(|f| f.trim_matches('"').to_string());
    let bold = css(&tstyle, "font-weight").is_some_and(|v| v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 700));
    let italic = css(&tstyle, "font-style").is_some_and(|v| v == "italic" || v == "oblique");
    let size = book::fontwork_size_pt(&text.replace("&#10;", "\n"), (w * 25.4 / 72.0) as f32, (h * 25.4 / 72.0) as f32, bold);
    // The letters take the colour of the outline when the shape has one (it is drawn unless
    // `stroked` is false) and the colour of the fill otherwise
    let stroked = !matches!(attr(head, "stroked"), Some("f") | Some("false"));
    let line = attr(head, "strokecolor").and_then(colour).unwrap_or_else(|| "000000".into());
    let fill = attr(head, "fillcolor").and_then(colour).unwrap_or_else(|| "000000".into());
    let letters = if stroked { line } else { fill };
    // placement: relative to what, by an offset or by an alignment
    let place = |dir: &str, rel_default: &str, offset: Option<&str>, rels: &[(&str, &str)], aligns: &[&str]| {
        let rel = css(style, &format!("mso-position-{dir}-relative")).unwrap_or(rel_default);
        let rel = rels.iter().find(|(k, _)| *k == rel).map_or(rel_default, |(_, v)| *v);
        let how = css(style, &format!("mso-position-{dir}")).unwrap_or("absolute");
        let body = if aligns.contains(&how) {
            format!("<wp:align>{how}</wp:align>")
        } else {
            let pt = offset.and_then(pt_of).unwrap_or(0.0);
            format!("<wp:posOffset>{}</wp:posOffset>", (pt * 12700.0).round() as i64)
        };
        (rel.to_string(), body)
    };
    let (hrel, hbody) = place(
        "horizontal",
        "column",
        css(style, "margin-left"),
        &[("margin", "margin"), ("page", "page"), ("text", "column"), ("char", "character"),
          ("left-margin-area", "leftMargin"), ("right-margin-area", "rightMargin"),
          ("inner-margin-area", "insideMargin"), ("outer-margin-area", "outsideMargin")],
        &["left", "center", "right"],
    );
    let (vrel, vbody) = place(
        "vertical",
        "paragraph",
        css(style, "margin-top"),
        &[("margin", "margin"), ("page", "page"), ("text", "paragraph"), ("line", "line"),
          ("top-margin-area", "topMargin"), ("bottom-margin-area", "bottomMargin")],
        &["top", "center", "bottom"],
    );
    let font = face.map_or(String::new(), |f| {
        format!("<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\"/>")
    });
    let (cx, cy) = ((w * 12700.0).round() as i64, (h * 12700.0).round() as i64);
    Some(format!(
        concat!(
            r#"<w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="{hrel}">{hbody}</wp:positionH>"#,
            r#"<wp:positionV relativeFrom="{vrel}">{vbody}</wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:wrapNone/>"#,
            r#"<wp:docPr id="0" name="jotextart"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
            r#"<wps:wsp><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr><wps:txbx><w:txbxContent><w:p><w:pPr><w:jc w:val="center"/></w:pPr>"#,
            r#"<w:r><w:rPr>{font}{bold}{italic}<w:color w:val="{letters}"/><w:sz w:val="{sz}"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:txbxContent></wps:txbx>"#,
            r#"<wps:bodyPr lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>"#
        ),
        hrel = hrel,
        hbody = hbody,
        vrel = vrel,
        vbody = vbody,
        cx = cx,
        cy = cy,
        font = font,
        bold = if bold { "<w:b/>" } else { "" },
        italic = if italic { "<w:i/>" } else { "" },
        letters = letters,
        sz = (size * 2.0).round() as i64,
        text = text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The VML shape Word 16.0 (build 20625, 2026-12-11) saved for a WordArt "ワードアート":
    /// 1 in from the left of the page, 640 pt from its top, 3 in x 36 pt, with an outline
    const PICT: &str = r##"<w:pict><v:shapetype id="_x0000_t136" coordsize="21600,21600" o:spt="136"><v:textpath on="t" fitshape="t"/></v:shapetype><v:shape id="_x0000_s1026" type="#_x0000_t136" style="position:absolute;margin-left:1in;margin-top:640pt;width:3in;height:36pt;z-index:251659264;mso-position-horizontal:absolute;mso-position-horizontal-relative:page;mso-position-vertical:absolute;mso-position-vertical-relative:page"><v:shadow color="#868686"/><v:textpath style="font-family:&quot;MS Gothic&quot;;v-text-reverse:t;v-text-kern:t" trim="t" fitpath="t" string="ワードアート"/><w10:wrap anchorx="page" anchory="page"/></v:shape></w:pict>"##;

    #[test]
    fn a_vml_text_path_becomes_a_plain_text_box_in_the_colour_of_its_outline() {
        let d = vml_text_art(PICT).expect("not made");
        assert!(d.contains(r#"<wp:positionH relativeFrom="page"><wp:posOffset>914400</wp:posOffset>"#), "{d}");
        assert!(d.contains(r#"<wp:positionV relativeFrom="page"><wp:posOffset>8128000</wp:posOffset>"#), "{d}");
        assert!(d.contains(r#"<wp:extent cx="2743200" cy="457200"/>"#), "{d}");
        assert!(d.contains(r#"w:eastAsia="MS Gothic""#) && d.contains(r#"<w:color w:val="000000"/>"#), "{d}");
        assert!(d.contains("ワードアート"));
        // 6 full-width letters in 216 x 36 pt: the width gives 216 x 0.95 / 6 = 34.2 pt, the height 28.8 pt
        assert!(d.contains(r#"<w:sz w:val="58"/>"#), "{d}");
    }

    #[test]
    fn a_shape_without_an_outline_takes_the_fill_and_one_that_is_not_placed_is_not_made() {
        let d = vml_text_art(&PICT.replace("<v:shape id", r##"<v:shape stroked="f" fillcolor="#c00000" id"##)).unwrap();
        assert!(d.contains(r#"<w:color w:val="C00000"/>"#), "{d}");
        assert_eq!(vml_text_art(&PICT.replace("position:absolute", "position:static")), None);
    }

    /// A save writes the `w:pict` back as it was; the plain text box is only for display
    #[test]
    fn a_save_keeps_the_vml_text_art_as_it_was() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let o: zip::write::FileOptions<'_, ()> = Default::default();
        let mut put = |n: &str, d: &[u8]| {
            zip.start_file(n, o).unwrap();
            zip.write_all(d).unwrap();
        };
        put("[Content_Types].xml", br#"<Types xmlns="ct"><Default Extension="xml" ContentType="application/xml"/></Types>"#);
        put("_rels/.rels", br#"<Relationships xmlns="r"/>"#);
        put("word/styles.xml", br#"<w:styles xmlns:w="x"/>"#);
        let body = format!(
            r#"<w:document xmlns:w="w" xmlns:v="v" xmlns:o="o" xmlns:w10="w10"><w:body><w:p><w:r>{PICT}</w:r></w:p></w:body></w:document>"#
        );
        put("word/document.xml", body.as_bytes());
        let src = zip.finish().unwrap().into_inner();
        let (doc, _) = crate::read(std::io::Cursor::new(&src)).unwrap();
        let p = doc.paragraphs().next().unwrap();
        assert!(p.anchors.iter().any(|a| a.contains("v:textpath") && vml_text_art(a).is_some()), "{:?}", p.anchors);
        let mut out = Vec::new();
        crate::write_with(&doc, Some(std::io::Cursor::new(&src)), std::io::Cursor::new(&mut out)).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&out)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
        assert!(xml.contains(r#"string="ワードアート""#) && xml.contains("v-text-reverse:t") && !xml.contains("jotextart"), "{xml}");
    }
}
