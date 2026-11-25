//! Macros that a file carries. officework never runs them (SEKKEI "決め: ODF を先にする",
//! "開く=実行しない"), and its writers do not write them: a save would drop them. The
//! readers look for them with these functions and keep the result in the model
//! (`Book::macro_parts`, `Document::macro_parts`), so that the open and the save can both
//! say so.

/// The macros of an OpenDocument package: `names` are the file names of the zip, `texts` the
/// text of `META-INF/manifest.xml`, `content.xml` and `styles.xml` (any of them may be
/// absent). Returns what was found, without repeats: `basic` (the `Basic/` and `Dialogs/`
/// libraries), `python` (the `Scripts/` folder) and `event-listener` (a document or a
/// control that calls a macro: `office:event-listeners`, `script:event-listener` or a
/// `vnd.sun.star.script:` link).
pub fn odf(names: &[&str], texts: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut put = |s: &str| {
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    };
    for n in names {
        if n.starts_with("Basic/") || n.starts_with("Dialogs/") {
            put("basic");
        } else if n.starts_with("Scripts/") {
            put("python");
        }
    }
    for t in texts {
        if t.contains("manifest:full-path=\"Basic/") || t.contains("manifest:full-path=\"Dialogs/") {
            put("basic");
        }
        if t.contains("manifest:full-path=\"Scripts/") {
            put("python");
        }
        if t.contains("<office:event-listeners") || t.contains("<script:event-listener") || t.contains("vnd.sun.star.script:") {
            put("event-listener");
        }
    }
    out
}

/// The macros of an Office Open XML package (docx, xlsx): the VBA project
/// (`vbaProject.bin`), the Excel 4 macro sheets, and a content type that says macro-enabled
/// (the `.docm` and `.xlsm` types) in `[Content_Types].xml`. Returns `vba` once when any is
/// there.
pub fn ooxml(names: &[&str], content_types: &str) -> Vec<String> {
    let found = names.iter().any(|n| {
        let l = n.to_ascii_lowercase();
        l.ends_with("vbaproject.bin") || l.ends_with("vbadata.xml") || l.contains("/macrosheets/")
    }) || content_types.contains("macroEnabled");
    if found {
        vec!["vba".to_string()]
    } else {
        Vec::new()
    }
}

/// The one line that says what the parts are, for the notes of a reader and a writer
pub fn describe(parts: &[String]) -> String {
    let what: Vec<&str> = parts
        .iter()
        .map(|p| match p.as_str() {
            "basic" => "Basic",
            "python" => "Python",
            "event-listener" => "event listeners",
            "vba" => "VBA",
            other => other,
        })
        .collect();
    what.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_odf_package_with_libraries_and_listeners_is_found() {
        assert!(odf(&["content.xml", "mimetype"], &["<office:scripts/>"]).is_empty());
        assert_eq!(odf(&["Basic/Standard/Module1.xml", "Basic/script-lc.xml"], &[]), vec!["basic"]);
        assert_eq!(odf(&["Scripts/python/a.py"], &[]), vec!["python"]);
        let c = "<office:event-listeners><script:event-listener xlink:href=\"vnd.sun.star.script:x\"/></office:event-listeners>";
        assert_eq!(odf(&[], &[c]), vec!["event-listener"]);
        assert_eq!(odf(&[], &["<manifest:file-entry manifest:full-path=\"Basic/\" />"]), vec!["basic"]);
    }

    #[test]
    fn an_ooxml_package_with_vba_is_found() {
        assert!(ooxml(&["word/document.xml"], "<Types/>").is_empty());
        assert_eq!(ooxml(&["xl/vbaProject.bin"], ""), vec!["vba"]);
        assert_eq!(ooxml(&["word/document.xml"], "application/vnd.ms-word.document.macroEnabled.main+xml"), vec!["vba"]);
        assert_eq!(describe(&["basic".into(), "event-listener".into()]), "Basic, event listeners");
    }
}
