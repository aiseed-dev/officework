//! **How many pixels wide Excel counts a digit** of a workbook's standard
//! font: the unit of every column width (ECMA-376 18.3.1.13).
//!
//! The standard counts a width in the widest digit "in pixels" and does not
//! say how wide that is for a font. Excel on Windows takes it from the font
//! it draws with, in whole pixels at 96 dpi, and it is not the digit's width
//! rounded: MS PGothic 11pt (5.5pt digits) is 8 pixels there, not 7, so the
//! same `width="14"` is 112 pixels, not 98. `mdw.txt` has what Excel gave for
//! the fonts of a Japanese Office at the usual sizes (`tools/gen_mdw.py`,
//! Excel 16.0.20527 on Windows 11, 2026-11-04). A print goes by the digit's
//! true width and does not change ([`crate::ColBasis::excel_print`]).

use std::collections::HashMap;
use std::sync::OnceLock;

/// A font name as the table keys it (see `row_fit`)
fn key(name: &str) -> String {
    let k: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c { 'ｍ' => 'm', 'ｓ' => 's', 'ｐ' => 'p', _ => c })
        .collect();
    match k.as_str() {
        "yugothic" => "游ゴシック".into(),
        "yumincho" => "游明朝".into(),
        "mspgothic" => "mspゴシック".into(),
        "msgothic" => "msゴシック".into(),
        "mspmincho" => "msp明朝".into(),
        "msmincho" => "ms明朝".into(),
        "meiryo" => "メイリオ".into(),
        _ => k,
    }
}

fn table() -> &'static HashMap<String, Vec<(f32, f32)>> {
    static T: OnceLock<HashMap<String, Vec<(f32, f32)>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = HashMap::new();
        for line in include_str!("mdw.txt").lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((names, vals)) = line.split_once(':') else { continue };
            let vals: Vec<(f32, f32)> = vals
                .split_whitespace()
                .filter_map(|v| v.split_once('='))
                .filter_map(|(s, p)| Some((s.parse().ok()?, p.parse().ok()?)))
                .collect();
            for n in names.split('|') {
                t.insert(key(n), vals.clone());
            }
        }
        t
    })
}

/// **The pixels Excel counts a digit of the font at `pt` points**, or None
/// for a font that was not measured. A size between two measured is the
/// nearer one's.
pub fn mdw_of(font: &str, pt: f32) -> Option<f32> {
    let vals = table().get(&key(font))?;
    vals.iter()
        .min_by(|a, b| (a.0 - pt).abs().total_cmp(&(b.0 - pt).abs()))
        .map(|(_, px)| *px)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Excel 16.0.20527 gave a column of 100 digits (2026-11-04)
    #[test]
    fn a_digit_is_as_wide_as_excel_counts_it() {
        assert_eq!(mdw_of("游ゴシック", 11.0), Some(8.0));
        assert_eq!(mdw_of("Yu Gothic", 14.0), Some(11.0));
        // The one that was counted as 7 pixels
        assert_eq!(mdw_of("ＭＳ Ｐゴシック", 11.0), Some(8.0));
        assert_eq!(mdw_of("MS PGothic", 11.0), Some(8.0));
        assert_eq!(mdw_of("Calibri", 11.0), Some(7.0));
        assert_eq!(mdw_of("Calibri", 14.0), Some(10.0));
        assert_eq!(mdw_of("そんな書体", 11.0), None);
    }
}
