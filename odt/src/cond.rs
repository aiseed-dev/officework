//! The condition of a section (`text:condition`, ODF 1.3 20.452): the formula
//! under which the section is hidden. A condition is not a macro: it is a
//! comparison, and it is worked out here.
//!
//! Only what LibreOffice's files hold most is worked out: `left == right`,
//! `left != right` and the words `EQ` and `NEQ`, where a side is a quoted string, a
//! number or the name of a variable the document declares
//! (`text:user-field-decl`). A name the document does not declare is an empty
//! string, as for LibreOffice (`_CS_Allgemein NEQ "1"` hides its section in a
//! file that declares no such variable). Anything else (`AND`, `OR`,
//! functions) is not worked out, and the section is hidden, which is what
//! LibreOffice 25.2 does with every conditional section of a file that has
//! no variables (checked with its PDF export on 2026-11-04).

use std::collections::BTreeMap;

/// Whether the condition is true; `None` when it is not one that is worked out here
pub fn eval(cond: &str, vars: &BTreeMap<String, String>) -> Option<bool> {
    let c = cond.trim();
    let c = c.strip_prefix("ooow:").or_else(|| c.strip_prefix("of:")).unwrap_or(c).trim();
    if c.is_empty() {
        return None;
    }
    // The operator is looked for outside quotes
    let mut ops: Vec<(usize, usize, bool)> = Vec::new(); // (start, length, equal)
    let b = c.as_bytes();
    let mut i = 0;
    let mut quote = false;
    while i < b.len() {
        if b[i] == b'"' {
            quote = !quote;
        }
        if !quote {
            let rest = &c[i..];
            if rest.starts_with("==") {
                ops.push((i, 2, true));
                i += 2;
                continue;
            }
            if rest.starts_with("!=") || rest.starts_with("<>") {
                ops.push((i, 2, false));
                i += 2;
                continue;
            }
            for (w, eq) in [(" NEQ ", false), (" EQ ", true)] {
                if rest.to_ascii_uppercase().starts_with(w) {
                    ops.push((i, w.len(), eq));
                    i += w.len() - 1;
                    break;
                }
            }
        }
        i += 1;
    }
    let [(at, len, eq)] = ops[..] else { return None };
    let (l, r) = (value(&c[..at], vars)?, value(&c[at + len..], vars)?);
    let same = match (l.parse::<f64>(), r.parse::<f64>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => l == r,
    };
    Some(same == eq)
}

/// A side of a comparison
fn value(s: &str, vars: &BTreeMap<String, String>) -> Option<String> {
    let s = s.trim();
    if let Some(q) = s.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return Some(q.to_string());
    }
    if s.parse::<f64>().is_ok() {
        return Some(s.to_string());
    }
    if s.is_empty() || !s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') {
        return None;
    }
    Some(vars.get(s).cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparisons_of_variables_and_literals_are_worked_out() {
        let mut v = BTreeMap::new();
        v.insert("Hide".to_string(), "No".to_string());
        v.insert("n".to_string(), "2".to_string());
        assert_eq!(eval(r#"ooow:Hide=="Yes""#, &v), Some(false));
        assert_eq!(eval(r#"ooow:Hide=="No""#, &v), Some(true));
        assert_eq!(eval("ooow:n == 2.0", &v), Some(true));
        assert_eq!(eval(r#"ooow:_CS_Allgemein NEQ "1""#, &v), Some(true));
        assert_eq!(eval("ooow:1==2", &v), Some(false));
        assert_eq!(eval("ooow:a==1 AND b==2", &v), None);
        assert_eq!(eval("", &v), None);
    }
}
