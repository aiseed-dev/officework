//! Read an odt and write it as an odt, to open the result in LibreOffice and
//! to compare it with the original.
//!
//! ```text
//! cargo run -q -p odt --example odt_odt -- in.odt out.odt
//! ```

fn main() -> Result<(), String> {
    let mut a = std::env::args().skip(1);
    let (src, dst) = match (a.next(), a.next()) {
        (Some(s), Some(d)) => (s, d),
        _ => return Err("usage: odt_odt <in.odt> <out.odt>".into()),
    };
    let f = std::fs::File::open(&src).map_err(|e| e.to_string())?;
    let (doc, rep) = odt::read(std::io::BufReader::new(f))?;
    for n in &rep.notes {
        eprintln!("not read: {n}");
    }
    let g = std::fs::File::create(&dst).map_err(|e| e.to_string())?;
    let w = odt::write_with(&doc, g, &odt::WriteOptions { record_changes: rep.record_changes })?;
    for n in &w.notes {
        eprintln!("not written: {n}");
    }
    Ok(())
}
