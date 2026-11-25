//! The search of the document: where a term stands in a text, with Euro-Office's two options of
//! the search panel (case sensitive, whole words only).

/// The lower case of a letter (the first letter of its lower case when that is several)
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// A letter that belongs to a word
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The first match of `term` at or after the byte `from`: (start, end) in bytes
pub(crate) fn find_from(text: &str, term: &str, from: usize, case: bool, whole: bool) -> Option<(usize, usize)> {
    if term.is_empty() {
        return None;
    }
    if case && !whole {
        let from = from.min(text.len());
        let from = (from..=text.len()).find(|i| text.is_char_boundary(*i))?;
        return text[from..].find(term).map(|i| (from + i, from + i + term.len()));
    }
    let letters: Vec<(usize, char)> = text.char_indices().collect();
    let want: Vec<char> = term.chars().map(|c| if case { c } else { lower(c) }).collect();
    let n = want.len();
    let start = letters.partition_point(|(b, _)| *b < from);
    let mut i = start;
    while i + n <= letters.len() {
        let hit = (0..n).all(|k| {
            let c = letters[i + k].1;
            (if case { c } else { lower(c) }) == want[k]
        });
        if hit {
            let before_ok = i == 0 || !word_char(letters[i - 1].1);
            let after_ok = i + n == letters.len() || !word_char(letters[i + n].1);
            if !whole || (before_ok && after_ok) {
                let s = letters[i].0;
                let e = if i + n < letters.len() { letters[i + n].0 } else { text.len() };
                return Some((s, e));
            }
        }
        i += 1;
    }
    None
}

/// Every match, from the start, one after the other
pub(crate) fn find_all(text: &str, term: &str, case: bool, whole: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some((s, e)) = find_from(text, term, at, case, whole) {
        out.push((s, e));
        at = e.max(s + 1);
        if out.len() >= 100_000 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_case_and_whole_words() {
        let t = "Cat cat concat CAT";
        assert_eq!(find_from(t, "cat", 0, true, false), Some((4, 7)));
        assert_eq!(find_from(t, "cat", 0, false, false), Some((0, 3)));
        assert_eq!(find_all(t, "cat", false, false).len(), 4);
        assert_eq!(find_all(t, "cat", false, true), vec![(0, 3), (4, 7), (15, 18)]);
        assert_eq!(find_all(t, "cat", true, true), vec![(4, 7)]);
    }

    #[test]
    fn japanese_and_offsets_in_bytes() {
        let t = "日本語の日本";
        assert_eq!(find_all(t, "日本", true, false), vec![(0, 6), (12, 18)]);
        assert_eq!(find_from(t, "日本", 1, true, false), Some((12, 18)));
        assert_eq!(find_all("ÉCOLE école", "école", false, false), vec![(0, 6), (7, 13)]);
    }
}
