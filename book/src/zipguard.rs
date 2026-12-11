//! The rule that bounds what a zip archive may expand to.
//!
//! A hostile file can be a few kilobytes and expand to many gigabytes. The size an entry declares
//! can be false, and several entries can point at the same compressed bytes, so the rule counts
//! what really comes out of each entry. This module has no `zip` dependency: a reader opens the
//! entries and hands each one to [`Guard::count`] (see `sheet::zip_guard`).

use std::io::Read;

/// How many bytes one archive may expand to, all entries together (1 GiB)
pub const EXPANDED_LIMIT: u64 = 1 << 30;

/// The most that deflate can expand: a compressed byte gives at most 1032 bytes. Stored entries do
/// not expand at all.
pub const DEFLATE_MAX_RATIO: u64 = 1032;

/// The error text of an archive that expands to more than the limit
pub fn too_big() -> String {
    "ファイルを展開した大きさが上限(1 GiB)を超えます。開きません".to_string()
}

/// Counts the bytes that the entries of one archive expand to
#[derive(Debug, Clone)]
pub struct Guard {
    limit: u64,
    declared: u64,
    counted: u64,
}

impl Default for Guard {
    fn default() -> Self {
        Self::new()
    }
}

impl Guard {
    pub fn new() -> Guard {
        Guard::with_limit(EXPANDED_LIMIT)
    }

    /// A guard with another limit, so that a test does not read a gigabyte
    pub fn with_limit(limit: u64) -> Guard {
        Guard { limit, declared: 0, counted: 0 }
    }

    /// Adds the compressed size of one entry
    pub fn declare(&mut self, compressed: u64) {
        self.declared = self.declared.saturating_add(compressed);
    }

    /// True when the declared compressed sizes already tell that the archive cannot expand past
    /// the limit, so that nothing needs to be counted. The reader of a zip stops at the compressed
    /// size, so a false uncompressed size cannot make an entry larger than this.
    pub fn cannot_exceed(&self) -> bool {
        self.declared.saturating_mul(DEFLATE_MAX_RATIO) <= self.limit
    }

    /// Reads `r` to its end and throws the bytes away. Gives `Err` as soon as the bytes of all the
    /// entries counted so far pass the limit, without reading on. A read error ends the entry
    /// quietly: the real read of that entry reports it later.
    pub fn count(&mut self, r: &mut dyn Read) -> Result<(), String> {
        let mut buf = [0u8; 64 * 1024];
        loop {
            match r.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    self.counted = self.counted.saturating_add(n as u64);
                    if self.counted > self.limit {
                        return Err(too_big());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    fn zeros(n: u64) -> impl Read {
        std::io::repeat(0).take(n)
    }

    #[test]
    fn under_the_limit_passes() {
        let mut g = Guard::with_limit(1000);
        assert!(g.count(&mut zeros(1000)).is_ok());
        assert!(g.count(&mut zeros(0)).is_ok());
    }

    #[test]
    fn over_the_limit_in_one_entry_is_refused() {
        let mut g = Guard::with_limit(1000);
        assert_eq!(g.count(&mut zeros(1001)), Err(too_big()));
    }

    #[test]
    fn over_the_limit_as_the_sum_of_several_is_refused() {
        let mut g = Guard::with_limit(1000);
        for _ in 0..4 {
            assert!(g.count(&mut zeros(250)).is_ok());
        }
        assert_eq!(g.count(&mut zeros(1)), Err(too_big()));
        let mut g = Guard::with_limit(1000);
        assert!(g.count(&mut zeros(600)).is_ok());
        assert!(g.count(&mut zeros(600)).is_err());
    }

    #[test]
    fn count_stops_reading_at_the_limit() {
        // An endless reader would never return if the count read on
        let mut g = Guard::with_limit(100_000);
        let mut r = std::io::repeat(7);
        assert!(g.count(&mut r).is_err());
    }

    #[test]
    fn a_read_error_ends_the_entry_quietly() {
        struct Broken(u8);
        impl Read for Broken {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0 == 0 {
                    return Err(std::io::Error::other("broken"));
                }
                self.0 -= 1;
                buf[0] = 1;
                Ok(1)
            }
        }
        let mut g = Guard::with_limit(1000);
        assert!(g.count(&mut Broken(3)).is_ok());
    }

    #[test]
    fn declared_sizes_decide_whether_counting_is_needed() {
        let mut g = Guard::with_limit(10 * DEFLATE_MAX_RATIO);
        g.declare(4);
        g.declare(6);
        assert!(g.cannot_exceed());
        g.declare(1);
        assert!(!g.cannot_exceed());
        // a sum that overflows does not wrap round to a small number
        g.declare(u64::MAX);
        g.declare(u64::MAX);
        assert!(!g.cannot_exceed());
    }

    #[test]
    fn the_defaults_are_one_gibibyte_and_the_deflate_ratio() {
        assert_eq!(EXPANDED_LIMIT, 1 << 30);
        assert_eq!(DEFLATE_MAX_RATIO, 1032);
        assert!(Guard::new().cannot_exceed());
        let mut g = Guard::new();
        g.declare((EXPANDED_LIMIT / DEFLATE_MAX_RATIO) + 1);
        assert!(!g.cannot_exceed());
    }
}
