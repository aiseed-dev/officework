//! The paper sizes both apps offer in their page size lists: Euro-Office's 17 sizes with its names
//! and order (FileMenuPanels.js `_defaultPaperSizeList`) and the Japanese ones beside them.
//! The names are the keys stored in commands and are not translated; `ui::papers` shows them.

/// Name, width and height in mm (portrait)
pub type Size = (&'static str, f32, f32);

/// The list as shown: Euro-Office's order, "B5 (JIS)" and "B4 (JIS)" after its "B5", "Hagaki"
/// after "A6". ISO B5 (176 x 250 mm) is Euro-Office's "B5"; JIS B5 (182 x 257 mm) is what
/// Japanese offices and printers call B5, as Word and LibreOffice do.
pub const SIZES: [Size; 20] = [
    ("US Letter", 215.9, 279.4),
    ("US Legal", 215.9, 355.6),
    ("A4", 210.0, 297.0),
    ("A5", 148.0, 210.0),
    ("B5", 176.0, 250.0),
    ("B5 (JIS)", 182.0, 257.0),
    ("B4 (JIS)", 257.0, 364.0),
    ("Envelope #10", 104.8, 241.3),
    ("Envelope DL", 110.0, 220.0),
    ("Tabloid", 279.4, 431.8),
    ("A3", 297.0, 420.0),
    ("Tabloid Oversize", 296.9, 457.2),
    ("ROC 16K", 196.8, 273.0),
    ("Envelope Choukei 3", 120.0, 235.0),
    ("Super B/A3", 305.0, 487.0),
    ("A0", 841.0, 1189.0),
    ("A1", 594.0, 841.0),
    ("A2", 420.0, 594.0),
    ("A6", 105.0, 148.0),
    ("Hagaki", 100.0, 148.0),
];

/// The size of a name in the list
pub fn size_of(name: &str) -> Option<Size> {
    SIZES.iter().copied().find(|(n, _, _)| *n == name)
}

/// The name of a paper from its width and height in mm (either way round; within 0.1 mm)
pub fn name_of(w: f32, h: f32) -> Option<&'static str> {
    let (a, b) = if w <= h { (w, h) } else { (h, w) };
    SIZES.iter().find(|(_, pw, ph)| (a - pw).abs() < 0.1 && (b - ph).abs() < 0.1).map(|(n, _, _)| *n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jis_sizes_sit_after_b5_and_are_named() {
        let names: Vec<_> = SIZES.iter().map(|s| s.0).collect();
        assert_eq!(&names[4..7], ["B5", "B5 (JIS)", "B4 (JIS)"]);
        assert_eq!(names[names.len() - 2..], ["A6", "Hagaki"]);
        assert_eq!(name_of(182.0, 257.0), Some("B5 (JIS)"));
        assert_eq!(name_of(364.0, 257.0), Some("B4 (JIS)"));
        assert_eq!(name_of(176.0, 250.0), Some("B5"));
        // JIS B5 in twips, as Word writes it, is 182 x 257 mm within 0.1 mm
        assert_eq!(name_of(10318.0 / 56.6929, 14570.0 / 56.6929), Some("B5 (JIS)"));
    }
}
