//! The paragraph styles LibreOffice has built in (its "pool styles").
//!
//! A file that uses one of these names without defining it gets LibreOffice's
//! own definition when LibreOffice opens it: a `text:h` with no style name
//! takes "Heading N", and a `text:p` can name "Title" or "Text body" without
//! the file saying what they look like. The values below were measured with
//! LibreOffice 25.2.3.2 on Linux: a file whose styles.xml defines none of them
//! was converted to fodt, and the styles that LibreOffice wrote out were
//! copied. (The sources, `sw/source/core/doc/DocumentStylePoolManager.cxx`,
//! are not part of the partial copy under vendor/.) The East Asian and
//! complex faces of "Heading" depend on the system's fonts (`Noto Sans CJK
//! SC` and `Unifont` here), so they are left out; only the Latin face and the
//! sizes are kept.
//!
//! The styles are added before the file's own, so that a style of the same
//! name in the file replaces the built-in one as a whole.

use std::fmt::Write;

/// `styles.xml` with the built-in styles
pub fn styles_xml() -> String {
    let mut s = String::from(r#"<office:document-styles><office:font-face-decls><style:font-face style:name="Liberation Sans" svg:font-family="'Liberation Sans'"/></office:font-face-decls><office:styles>"#);
    s.push_str(r#"<style:style style:name="Heading" style:family="paragraph" style:parent-style-name="Standard" style:next-style-name="Text_20_body"><style:paragraph-properties fo:margin-top="0.423cm" fo:margin-bottom="0.212cm" fo:keep-with-next="always"/><style:text-properties style:font-name="Liberation Sans" fo:font-size="14pt" style:font-size-asian="14pt"/></style:style>"#);
    // level, space above (cm), space below (cm), size (pt), italic
    let levels: [(u8, &str, &str, u8, bool); 10] = [
        (1, "0.423", "0.212", 18, false),
        (2, "0.353", "0.212", 16, false),
        (3, "0.247", "0.212", 14, false),
        (4, "0.212", "0.212", 13, true),
        (5, "0.212", "0.106", 12, false),
        (6, "0.106", "0.106", 12, true),
        (7, "0.106", "0.106", 10, false),
        (8, "0.106", "0.106", 10, true),
        (9, "0.106", "0.106", 9, false),
        (10, "0.106", "0.106", 9, false),
    ];
    for (n, top, bottom, size, italic) in levels {
        let it = if italic { r#" fo:font-style="italic" style:font-style-asian="italic""# } else { "" };
        let _ = write!(
            s,
            r#"<style:style style:name="Heading_20_{n}" style:display-name="Heading {n}" style:family="paragraph" style:parent-style-name="Heading" style:next-style-name="Text_20_body" style:default-outline-level="{n}"><style:paragraph-properties fo:margin-top="{top}cm" fo:margin-bottom="{bottom}cm"/><style:text-properties fo:font-size="{size}pt" fo:font-weight="bold" style:font-size-asian="{size}pt" style:font-weight-asian="bold"{it}/></style:style>"#
        );
    }
    s.push_str(concat!(
        r#"<style:style style:name="Title" style:family="paragraph" style:parent-style-name="Heading" style:next-style-name="Text_20_body"><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-size="28pt" fo:font-weight="bold" style:font-size-asian="28pt" style:font-weight-asian="bold"/></style:style>"#,
        r#"<style:style style:name="Subtitle" style:family="paragraph" style:parent-style-name="Heading" style:next-style-name="Text_20_body"><style:paragraph-properties fo:margin-top="0.106cm" fo:margin-bottom="0.212cm" fo:text-align="center"/><style:text-properties fo:font-size="18pt" style:font-size-asian="18pt"/></style:style>"#,
        r#"<style:style style:name="Text_20_body" style:display-name="Text body" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-top="0cm" fo:margin-bottom="0.247cm" fo:line-height="115%"/></style:style>"#,
        r#"<style:style style:name="Quotations" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-left="1cm" fo:margin-right="1cm" fo:margin-top="0cm" fo:margin-bottom="0.499cm" fo:text-indent="0cm"/></style:style>"#,
        r#"<style:style style:name="Footnote" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-left="0.6cm" fo:text-indent="-0.6cm"/><style:text-properties fo:font-size="10pt" style:font-size-asian="10pt"/></style:style>"#,
        r#"<style:style style:name="Caption" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-top="0.212cm" fo:margin-bottom="0.212cm"/><style:text-properties fo:font-size="10pt" fo:font-style="italic" style:font-size-asian="10pt" style:font-style-asian="italic"/></style:style>"#,
        r#"<style:style style:name="Sender" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-top="0cm" fo:margin-bottom="0.106cm"/></style:style>"#,
        r#"<style:style style:name="Marginalia" style:family="paragraph" style:parent-style-name="Text_20_body"><style:paragraph-properties fo:margin-left="4.001cm" fo:text-indent="0cm"/></style:style>"#,
        "</office:styles></office:document-styles>"
    ));
    s
}
