//! An odt that carries Basic or Python macros: they are never run, the open says so, and a
//! save says that it does not write them.

use std::io::{Cursor, Read, Write};

fn package(extra: &[(&str, &str)], content_extra: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("mimetype", o).unwrap();
    z.write_all(b"application/vnd.oasis.opendocument.text").unwrap();
    let content = format!(
        r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0" xmlns:xlink="http://www.w3.org/1999/xlink"><office:scripts>{content_extra}</office:scripts><office:body><office:text><text:p>本文</text:p></office:text></office:body></office:document-content>"#
    );
    for (n, t) in [("content.xml", content.as_str())].into_iter().chain(extra.iter().copied()) {
        z.start_file(n, o).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn names(bytes: &[u8]) -> Vec<String> {
    let z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    z.file_names().map(str::to_string).collect()
}

#[test]
fn a_plain_odt_has_no_macro_note() {
    let (d, rep) = crate::read(Cursor::new(package(&[], "<office:script/>"))).unwrap();
    assert!(d.macro_parts.is_empty() && !rep.notes.iter().any(|n| n.contains("マクロ")), "{:?}", rep.notes);
}

#[test]
fn macros_are_noted_on_open_and_not_written_on_save() {
    for (extra, listeners, what) in [
        (vec![("Basic/Standard/Module1.xml", "<x/>"), ("Basic/script-lc.xml", "<x/>")], "", "Basic"),
        (vec![("Scripts/python/a.py", "def f(): pass")], "", "Python"),
        (vec![], r#"<office:event-listeners><script:event-listener script:event-name="dom:load" xlink:href="vnd.sun.star.script:a.py$f?language=Python&amp;location=document"/></office:event-listeners>"#, "event listeners"),
    ] {
        let bytes = package(&extra, listeners);
        let (doc, rep) = crate::read(Cursor::new(bytes)).unwrap();
        assert!(rep.notes.iter().any(|n| n.contains("マクロ") && n.contains(what)), "{what}: {:?}", rep.notes);
        assert!(!doc.macro_parts.is_empty());
        // The save does not write them, and says so
        let mut out = Cursor::new(Vec::new());
        let w = crate::write_with(&doc, &mut out, &Default::default()).unwrap();
        assert!(w.notes.iter().any(|n| n.contains("マクロ") && n.contains("保存で失われる")), "{what}: {:?}", w.notes);
        let out = out.into_inner();
        assert!(!names(&out).iter().any(|n| n.starts_with("Basic/") || n.starts_with("Scripts/")), "{:?}", names(&out));
        let mut z = zip::ZipArchive::new(Cursor::new(&out)).unwrap();
        let mut content = String::new();
        z.by_name("content.xml").unwrap().read_to_string(&mut content).unwrap();
        assert!(!content.contains("event-listener") && !content.contains("vnd.sun.star.script"), "{content}");
        // What is written has none, so a second save says nothing
        let (again, rep2) = crate::read(Cursor::new(out)).unwrap();
        assert!(again.macro_parts.is_empty() && !rep2.notes.iter().any(|n| n.contains("マクロ")));
    }
}
