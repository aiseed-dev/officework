//! The paper size list as the apps show it. The data is `face::paper`; calc and writer both call
//! `labels()` for the rows and `display(name)` for one name, so JIS sizes are in both.

pub use face::paper::{name_of, size_of, Size, SIZES};

/// A length in mm as centimetres with at most two decimals, trailing zeros dropped
pub fn cm(mm: f32) -> String {
    let t = format!("{:.2}", mm / 10.0);
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The name of a size as shown: Euro-Office's names stay in English, "Hagaki" is translated
pub fn display(name: &str) -> String {
    match name {
        "Hagaki" => crate::t!("paper_hagaki").to_string(),
        n => n.to_string(),
    }
}

/// "A4 (21 x 29.7 cm)": a size as the list shows it
pub fn label(name: &str, w: f32, h: f32) -> String {
    format!("{} ({} x {} {})", display(name), cm(w.min(h)), cm(w.max(h)), crate::t!("rp_cm"))
}

/// The rows of the list: (name, label)
pub fn labels() -> Vec<(String, String)> {
    SIZES.iter().map(|(n, w, h)| (n.to_string(), label(n, *w, *h))).collect()
}
