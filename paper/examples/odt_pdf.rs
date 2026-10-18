//! Read an odt and write it as a PDF, to look at next to LibreOffice's.
//!
//! ```text
//! cargo run -q -p paper --example odt_pdf -- in.odt out.pdf
//! ```

fn main() -> Result<(), String> {
    let mut a = std::env::args().skip(1);
    let (src, dst) = match (a.next(), a.next()) {
        (Some(s), Some(d)) => (s, d),
        _ => return Err("usage: odt_pdf <in.odt> <out.pdf>".into()),
    };
    let f = std::fs::File::open(&src).map_err(|e| e.to_string())?;
    let (doc, rep) = odt::read(std::io::BufReader::new(f))?;
    for n in &rep.notes {
        eprintln!("not read: {n}");
    }
    let g = std::fs::File::create(&dst).map_err(|e| e.to_string())?;
    paper::doc_to_pdf(&doc, None, std::io::BufWriter::new(g))?;
    Ok(())
}
