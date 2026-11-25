//! A file Excel 16.0 (build 20625, 2026-11-26) saved after opening the output of
//! `xlfn_probe dyn`: dynamic arrays with `cm`, a `t="array"` formula of one cell, and a CSE formula.

use std::io::{Cursor, Read};

fn excel_file() -> &'static [u8] {
    include_bytes!("data/excel_dynamic_arrays.xlsx")
}

#[test]
fn excel_saved_dynamic_arrays_land_in_spills_and_cse_stays_cse() {
    let (b, _) = sheet::xlsx::read(Cursor::new(excel_file())).unwrap();
    let s = &b.sheets[0];
    let at = |a: &str| book::Pos::parse(a).unwrap();
    assert_eq!(s.spills.get(&at("C1")), Some(&(2, 2)));
    assert_eq!(s.spills.get(&at("F1")), Some(&(3, 1)));
    assert!(s.spills.contains_key(&at("H1")), "{:?}", s.spills);
    assert_eq!(s.spills.get(&at("I1")), Some(&(5, 1)));
    // The legacy array formula (no cm) and the plain formulas are not spills
    assert_eq!(s.cse.get(&at("M1")), Some(&(1, 1)));
    assert!(!s.spills.contains_key(&at("M1")) && !s.spills.contains_key(&at("K1")));
    assert!(s.cse.len() == 1, "{:?}", s.cse);
}

#[test]
fn what_we_write_for_the_same_book_has_the_xml_of_excel() {
    // Our metadata.xml is the one Excel wrote, except the line ending after the XML declaration
    let mut z = zip::ZipArchive::new(Cursor::new(excel_file())).unwrap();
    let mut theirs = String::new();
    z.by_name("xl/metadata.xml").unwrap().read_to_string(&mut theirs).unwrap();
    let (b, _) = sheet::xlsx::read(Cursor::new(excel_file())).unwrap();
    let mut buf = Cursor::new(Vec::new());
    sheet::xlsx::write(&b, &mut buf).unwrap();
    let mut z = zip::ZipArchive::new(Cursor::new(buf.into_inner())).unwrap();
    let mut ours = String::new();
    z.by_name("xl/metadata.xml").unwrap().read_to_string(&mut ours).unwrap();
    assert_eq!(ours, theirs.replace("\r\n", "\n"));
    let mut sheet_xml = String::new();
    z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut sheet_xml).unwrap();
    assert!(sheet_xml.contains(r#"<c r="C1" cm="1"><f t="array" ref="C1:D2">"#), "{sheet_xml}");
    assert!(sheet_xml.contains(r#"<c r="H1" cm="1"><f t="array" ref="H1">"#), "{sheet_xml}");
    assert!(sheet_xml.contains(r#"<c r="M1"><f t="array" ref="M1">"#), "{sheet_xml}");
}
