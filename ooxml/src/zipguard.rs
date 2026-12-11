//! The limit on what a zip archive may expand to, applied to an opened archive. The same function
//! is `sheet::zip_guard`; `ooxml` does not depend on `sheet`, so it has its own copy. The rule is
//! `book::zipguard`.

use std::io::{Read, Seek};

use book::zipguard::Guard;

/// Refuses an archive that expands to more than `book::zipguard::EXPANDED_LIMIT` bytes. Call it
/// right after `ZipArchive::new`, before any entry is read.
pub fn zip_guard<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<(), String> {
    zip_guard_with(zip, book::zipguard::EXPANDED_LIMIT)
}

/// The same with another limit (for tests)
pub fn zip_guard_with<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, limit: u64) -> Result<(), String> {
    let mut guard = Guard::with_limit(limit);
    for i in 0..zip.len() {
        if let Ok(f) = zip.by_index_raw(i) {
            guard.declare(f.compressed_size());
        }
    }
    if guard.cannot_exceed() {
        return Ok(());
    }
    for i in 0..zip.len() {
        // An entry that cannot be opened (a method that is not supported, encrypted) is skipped:
        // the reader that needs it reports that
        if let Ok(mut f) = zip.by_index(i) {
            guard.count(&mut f)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn archive(entries: usize, size: usize) -> zip::ZipArchive<Cursor<Vec<u8>>> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for k in 0..entries {
            w.start_file(format!("part{k}.xml"), opts).unwrap();
            w.write_all(&vec![0u8; size]).unwrap();
        }
        zip::ZipArchive::new(Cursor::new(w.finish().unwrap().into_inner())).unwrap()
    }

    #[test]
    fn a_small_archive_expanding_past_the_limit_is_refused() {
        assert!(zip_guard_with(&mut archive(1, 4 << 20), 8 << 20).is_ok());
        assert_eq!(zip_guard_with(&mut archive(1, 4 << 20), 1 << 20), Err(book::zipguard::too_big()));
        assert!(zip_guard_with(&mut archive(4, 1 << 20), 3 << 20).is_err());
        assert!(zip_guard(&mut archive(3, 1 << 20)).is_ok());
    }
}
