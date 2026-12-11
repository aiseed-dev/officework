//! How big text art (ODF Fontwork) is drawn when it is shown as plain text.
//!
//! The owner decided (2026-12-11) that text art is shown flat, without warping.
//! LibreOffice fits the text to the shape's box and ignores the size of its text
//! style, so the size here comes from the box too. The ods reader and the odt
//! reader both call [`fontwork_size_pt`], so the two cannot drift apart.
//!
//! Compared with LibreOffice 26.8.3.1 (2026-12-11) on a shape of 2.99 cm x 0.66 cm
//! and one of 2.63 cm x 0.59 cm, both with the text "フォントワーク" in bold 32 pt:
//! LibreOffice stretches the letters until they fill the width of the box, and the
//! ink of the letters is 0.83 and 0.77 times as high as the box. A flat line cannot
//! be stretched, so the size is the largest one for which the line fits the width,
//! and at most [`HEIGHT_FACTOR`] times the height of the box.

/// The largest size, as a part of the height of the box. LibreOffice's letters are
/// 0.77 to 0.83 times as high as the box (mean 0.8); a font of this size has ink
/// a little lower than itself, so the letters never touch the edges
pub const HEIGHT_FACTOR: f32 = 0.8;

/// The part of the width of the box the line may use. The rest keeps a line from
/// wrapping when the width of a letter is a little more than estimated
pub const WIDTH_FACTOR: f32 = 0.95;

/// The width of one character in em. The layout is not available when a file is
/// read, so the width is estimated by the kind of character: a full-width
/// character is 1 em, a half-width kana 0.5, a letter or digit of a Latin font
/// about 0.55 (0.6 when bold), a space 0.3
fn em_of(c: char, bold: bool) -> f32 {
    match c {
        ' ' | '\t' | '\u{a0}' => 0.3,
        '\u{ff61}'..='\u{ff9f}' => 0.5,
        c if c.is_ascii() => {
            if bold {
                0.6
            } else {
                0.55
            }
        }
        _ => 1.0,
    }
}

/// The size in points of text art shown as plain text in a box of `w_mm` x `h_mm`.
/// `text` has one line per paragraph. The text is on one line and does not wrap:
/// the widest line must fit the width, and all lines together the height
pub fn fontwork_size_pt(text: &str, w_mm: f32, h_mm: f32, bold: bool) -> f32 {
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len().max(1) as f32;
    let em = lines.iter().map(|l| l.chars().map(|c| em_of(c, bold)).sum::<f32>()).fold(0.0f32, f32::max).max(1.0);
    let (wp, hp) = (w_mm / 25.4 * 72.0, h_mm / 25.4 * 72.0);
    (wp * WIDTH_FACTOR / em).min(hp * HEIGHT_FACTOR / n).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_box_is_limited_by_its_height_and_a_narrow_one_by_its_width() {
        // 8 cm x 2 cm, 3 full-width characters: the height gives 0.8 x 56.7 pt
        let s = fontwork_size_pt("見積書", 80.0, 20.0, false);
        assert!((s - 45.35).abs() < 0.1, "{s}");
        // 2.99 cm x 0.66 cm, 7 full-width characters: the width gives 12 pt
        let s = fontwork_size_pt("フォントワーク", 29.93, 6.59, true);
        assert!((s - 11.5).abs() < 0.3, "{s}");
        // Two lines share the height
        assert!(fontwork_size_pt("ab\ncd", 200.0, 10.0, false) < fontwork_size_pt("ab", 200.0, 10.0, false));
    }
}
