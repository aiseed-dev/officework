//! Read an odt and write it as a docx, the way the app saves an opened odt,
//! to open the result in LibreOffice and count the tracked changes there.
//!
//! ```text
//! cargo run -q -p odt --example odt_docx -- in.odt out.docx
//! ```

fn main() -> Result<(), String> {
    let mut a = std::env::args().skip(1);
    let (src, dst) = match (a.next(), a.next()) {
        (Some(s), Some(d)) => (s, d),
        _ => return Err("usage: odt_docx <in.odt> <out.docx>".into()),
    };
    let f = std::fs::File::open(&src).map_err(|e| e.to_string())?;
    let (doc, rep) = odt::read(std::io::BufReader::new(f))?;
    for n in &rep.notes {
        eprintln!("not read: {n}");
    }
    let g = std::fs::File::create(&dst).map_err(|e| e.to_string())?;
    ooxml::write(&doc, g)
}
