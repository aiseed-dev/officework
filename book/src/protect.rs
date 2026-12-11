//! Passwords of sheet and workbook protection.
//!
//! A protected sheet or workbook may carry a password. The file keeps only a hash of it.
//! ECMA-376 18.3.1.85 (sheetProtection) and 18.2.29 (workbookProtection) name the attributes:
//! `algorithmName`, `hashValue`, `saltValue`, `spinCount` (the hash of the strong kind) and
//! `password` (the 16-bit hash of the old kind). OpenDocument keeps `table:protection-key`
//! with `table:protection-key-digest-algorithm`.
//!
//! The hash is kept as the file wrote it, so that saving never drops a password and a
//! password made here can be checked again. A hash of a kind this module cannot compute
//! (for example MD5 or the key of another file format) is kept as it is and cannot be
//! checked: [`ProtectKey::check`] then answers `None`.

use base64_min::{decode, encode};
use sha2::{Digest, Sha256, Sha384, Sha512};

/// The password hash of a protected sheet or workbook, as the file wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProtectKey {
    /// xlsx: `algorithmName`, `hashValue`, `saltValue`, `spinCount` and `password`, with the
    /// names the sheet uses (a workbook adds the prefix `workbook` in the file).
    pub xlsx: Vec<(String, String)>,
    /// ods: (`protection-key`, `protection-key-digest-algorithm`)
    pub ods: Option<(String, String)>,
}

impl ProtectKey {
    fn get(&self, k: &str) -> Option<&str> {
        self.xlsx.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    /// A new key for `password`: SHA-512 with a random salt and 100000 rounds (what Excel
    /// writes), and the SHA-256 key of OpenDocument.
    pub fn new(password: &str) -> ProtectKey {
        let salt = random_salt();
        let spin = 100_000u32;
        let hash = strong_hash("SHA-512", &salt, password, spin).unwrap_or_default();
        let ods = {
            let d = Sha256::digest(password.as_bytes());
            (encode(&d), "http://www.w3.org/2000/09/xmldsig#sha256".to_string())
        };
        ProtectKey {
            xlsx: vec![
                ("algorithmName".into(), "SHA-512".into()),
                ("hashValue".into(), encode(&hash)),
                ("saltValue".into(), encode(&salt)),
                ("spinCount".into(), spin.to_string()),
            ],
            ods: Some(ods),
        }
    }

    /// Does `password` open the protection? `None` when the hash is of a kind that cannot
    /// be computed here.
    pub fn check(&self, password: &str) -> Option<bool> {
        if let (Some(alg), Some(hash), Some(salt)) = (self.get("algorithmName"), self.get("hashValue"), self.get("saltValue")) {
            let spin: u32 = self.get("spinCount").and_then(|s| s.parse().ok()).unwrap_or(0);
            // A file can ask for billions of rounds and hang the app when a
            // password is typed. Above the limit the hash is not computed
            if spin > MAX_SPIN_COUNT {
                return None;
            }
            let want = decode(hash)?;
            let got = strong_hash(alg, &decode(salt)?, password, spin)?;
            return Some(want == got);
        }
        if let Some(old) = self.get("password") {
            return Some(old.eq_ignore_ascii_case(&legacy_hash(password)));
        }
        if let Some((key, alg)) = &self.ods {
            let got = match alg.rsplit('#').next().unwrap_or("") {
                "sha256" => Sha256::digest(password.as_bytes()).to_vec(),
                _ => return None,
            };
            return Some(decode(key)? == got);
        }
        None
    }

    /// True when the xlsx side has nothing, so that a save to xlsx cannot keep the password.
    pub fn lacks_xlsx(&self) -> bool {
        self.xlsx.is_empty()
    }
}

fn random_salt() -> Vec<u8> {
    use std::hash::{BuildHasher, Hasher};
    let mut out = Vec::with_capacity(16);
    while out.len() < 16 {
        // RandomState is seeded from the operating system for every value
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        out.extend_from_slice(&h.finish().to_le_bytes());
    }
    out
}

/// The most rounds of hashing done for a `spinCount` read from a file. ECMA-376 sets no
/// maximum for the protection of a sheet; this is the maximum [MS-OFFCRYPTO] sets for the
/// same loop in file encryption (`ST_SpinCount`). Word and Excel write 100,000.
const MAX_SPIN_COUNT: u32 = 10_000_000;

/// ECMA-376 Part 4, 14.8.2.1: H0 = H(salt + password in UTF-16LE), then spinCount rounds
/// of H(previous + 4 byte counter, little endian).
fn strong_hash(alg: &str, salt: &[u8], password: &str, spin: u32) -> Option<Vec<u8>> {
    fn run<D: Digest>(salt: &[u8], password: &str, spin: u32) -> Vec<u8> {
        let mut first = salt.to_vec();
        for u in password.encode_utf16() {
            first.extend_from_slice(&u.to_le_bytes());
        }
        let mut h = D::digest(&first).to_vec();
        for i in 0..spin {
            let mut next = h;
            next.extend_from_slice(&i.to_le_bytes());
            h = D::digest(&next).to_vec();
        }
        h
    }
    Some(match alg {
        "SHA-512" => run::<Sha512>(salt, password, spin),
        "SHA-384" => run::<Sha384>(salt, password, spin),
        "SHA-256" => run::<Sha256>(salt, password, spin),
        _ => return None,
    })
}

/// The 16-bit hash of the old `password` attribute (ECMA-376 18.2.29), four hex digits.
pub fn legacy_hash(password: &str) -> String {
    let chars: Vec<u16> = password.encode_utf16().collect();
    let mut hash: u16 = 0;
    for &c in chars.iter().rev() {
        hash = ((hash >> 14) & 1) | ((hash << 1) & 0x7fff);
        hash ^= c;
    }
    hash = ((hash >> 14) & 1) | ((hash << 1) & 0x7fff);
    hash ^= chars.len() as u16;
    hash ^= 0xCE4B;
    format!("{hash:04X}")
}

/// Base64 without a dependency (standard alphabet, padded).
mod base64_min {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(b: &[u8]) -> String {
        let mut o = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            o.push(A[(n >> 18) as usize & 63] as char);
            o.push(A[(n >> 12) as usize & 63] as char);
            o.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
            o.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
        }
        o
    }

    pub fn decode(s: &str) -> Option<Vec<u8>> {
        let mut o = Vec::new();
        let mut buf = 0u32;
        let mut bits = 0;
        for ch in s.trim().bytes() {
            if ch == b'=' {
                break;
            }
            let v = A.iter().position(|a| *a == ch)? as u32;
            buf = buf << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                o.push((buf >> bits) as u8);
                buf &= (1 << bits) - 1;
            }
        }
        Some(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_checks_its_password_only() {
        let k = ProtectKey::new("pässwörd");
        assert_eq!(k.check("pässwörd"), Some(true));
        assert_eq!(k.check("password"), Some(false));
        assert_eq!(k.get("algorithmName"), Some("SHA-512"));
        assert_eq!(k.ods.as_ref().map(|o| o.1.as_str()), Some("http://www.w3.org/2000/09/xmldsig#sha256"));
    }

    #[test]
    fn the_old_hash_is_the_one_excel_writes() {
        // The value Excel writes for the password "test" (ECMA-376 18.2.29 example style)
        assert_eq!(legacy_hash("test"), "CBEB");
        let k = ProtectKey { xlsx: vec![("password".into(), "CBEB".into())], ods: None };
        assert_eq!(k.check("test"), Some(true));
        assert_eq!(k.check("tesT"), Some(false));
    }

    #[test]
    fn a_hash_of_an_unknown_kind_cannot_be_checked() {
        let k = ProtectKey { xlsx: vec![("algorithmName".into(), "MD5".into()), ("hashValue".into(), "AAAA".into()), ("saltValue".into(), "AAAA".into())], ods: None };
        assert_eq!(k.check("x"), None);
    }

    /// A `spinCount` above the limit is not run: the password cannot be checked,
    /// and the answer comes at once.
    #[test]
    fn a_spin_count_above_the_limit_is_not_hashed() {
        let k = ProtectKey {
            xlsx: vec![
                ("algorithmName".into(), "SHA-512".into()),
                ("hashValue".into(), "AAAA".into()),
                ("saltValue".into(), "AAAA".into()),
                ("spinCount".into(), "4000000000".into()),
            ],
            ods: None,
        };
        let t = std::time::Instant::now();
        assert_eq!(k.check("x"), None);
        assert!(t.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn base64_round_trips() {
        for n in 0..9 {
            let v: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(decode(&encode(&v)).unwrap(), v);
        }
        assert_eq!(encode(b"Man"), "TWFu");
    }
}
