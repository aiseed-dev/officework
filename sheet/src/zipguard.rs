//! The limit on what a zip archive may expand to, applied to an opened archive.
//! The rule itself is `book::zipguard`.

use std::io::{Read, Seek};

use book::zipguard::Guard;

/// Refuses an archive that expands to more than `book::zipguard::EXPANDED_LIMIT` bytes. Call it
/// right after `ZipArchive::new`, before any entry is read.
pub fn zip_guard<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<(), String> {
    zip_guard_with(zip, book::zipguard::EXPANDED_LIMIT)
}

/// The same with a guard of another limit (for tests)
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

    /// An archive of `entries` entries, each of `size` zero bytes (deflated: a few kilobytes)
    fn archive(entries: usize, size: usize) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for k in 0..entries {
            w.start_file(format!("part{k}.xml"), opts).unwrap();
            w.write_all(&vec![0u8; size]).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn open(bytes: Vec<u8>) -> zip::ZipArchive<Cursor<Vec<u8>>> {
        zip::ZipArchive::new(Cursor::new(bytes)).unwrap()
    }

    #[test]
    fn a_small_archive_expanding_past_the_limit_is_refused() {
        let bytes = archive(1, 4 << 20);
        assert!(bytes.len() < 20_000, "{}", bytes.len());
        // A limit above the size passes. The ratio rule alone cannot tell: 4 MiB is more than
        // the compressed size times 1032 for this limit, so the entries are counted
        assert!(zip_guard_with(&mut open(bytes.clone()), 8 << 20).is_ok());
        assert_eq!(zip_guard_with(&mut open(bytes), 1 << 20), Err(book::zipguard::too_big()));
    }

    #[test]
    fn the_sum_of_the_entries_is_counted() {
        let bytes = archive(4, 1 << 20);
        assert!(zip_guard_with(&mut open(bytes.clone()), 5 << 20).is_ok());
        assert!(zip_guard_with(&mut open(bytes), 3 << 20).is_err());
    }

    #[test]
    fn an_archive_that_cannot_exceed_is_not_read() {
        // 1 GiB limit, a few kilobytes of archive: the declared sizes settle it
        let bytes = archive(3, 1 << 20);
        assert!(zip_guard(&mut open(bytes)).is_ok());
    }

    /// Run by hand: `cargo test -p sheet --release zipguard_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn zipguard_cost() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../sample/写真の台帳.xlsx");
        let bytes = std::fs::read(path).expect("sample file");
        let mut best_read = u128::MAX;
        let mut best_guard = u128::MAX;
        for _ in 0..7 {
            let t = std::time::Instant::now();
            let _ = crate::xlsx::read(Cursor::new(&bytes)).expect("reads");
            best_read = best_read.min(t.elapsed().as_micros());
            let mut z = open(bytes.clone());
            let t = std::time::Instant::now();
            // the declared sizes settle it; this is the guard as the readers call it
            zip_guard(&mut z).expect("passes");
            best_guard = best_guard.min(t.elapsed().as_micros());
        }
        eprintln!("xlsx::read {best_read} us, zip_guard alone {best_guard} us ({} bytes)", bytes.len());
    }

    #[test]
    fn an_empty_archive_passes() {
        assert!(zip_guard(&mut open(archive(0, 0))).is_ok());
    }
}
