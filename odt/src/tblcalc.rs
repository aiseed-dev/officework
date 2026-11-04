//! The formulas of a Writer table (`table:formula` of a cell, ODF 1.3 9.1.4 with the
//! `ooow:` prefix). LibreOffice works them out again when it lays the document out, so
//! its PDF shows the sum of the cells now and not the value the file stored (the sample
//! `incorrectsum.odt` stores 0 € where LibreOffice shows 1,278 €).
//!
//! The words of the formula are Writer's own, not those of a spreadsheet: a cell is
//! named by `<B3>`, a range by `<A1:B2>`, a function takes a range without brackets
//! (`sum <A1:B2>`) or a list in brackets whose items end in `|` (`max(<A1>|<B1>)`).
//! A formula is translated here into the words of the calc engine of the program
//! (`book::calc`), which works it out, so that the order of the cells and a circular
//! reference are not worked out a second time.
//!
//! A cell is named by its place among the cells of its row: a cell that a column
//! span covers has no name, and the cell below a row span has one but no value.
//! What LibreOffice does was checked in its PDF export (25.2, 2026-11-05).

use std::collections::HashMap;

/// A cell of the table as the formulas see it
#[derive(Debug, Clone, Default)]
pub struct TBox {
    /// The number the cell holds; `None` for a cell with no number (its text is not one)
    pub value: Option<f64>,
    /// The formula of the cell in Writer's words
    pub formula: Option<String>,
    /// The cell below a row span: it has a name but no value, and a formula that names it
    /// alone is faulty
    pub covered: bool,
}

/// The number a cell's text reads as, in the way LibreOffice reads it in a table with the
/// settings of this program (`.` for the decimal point, `,` between thousands):
/// `1,000`, `-3`, `7%` (0.07), `(4)` (-4) and `1e3` are numbers; `5 abc` and `€5` are not
pub fn parse_number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let (t, negative) = match t.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        Some(inner) => (inner.trim(), true),
        None => (t, false),
    };
    let (t, percent) = match t.strip_suffix('%') {
        Some(r) => (r.trim_end(), true),
        None => (t, false),
    };
    let digits = t.trim_start_matches(['-', '+']);
    let sign = &t[..t.len() - digits.len()];
    // Thousands separators stand every three digits
    let (int, frac) = match digits.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (digits, None),
    };
    let groups: Vec<&str> = int.split(',').collect();
    let grouped = groups.len() > 1 && !groups[0].is_empty() && groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3);
    let int = if grouped { groups.concat() } else { int.to_string() };
    let plain = match frac {
        Some(f) => format!("{sign}{int}.{f}"),
        None => format!("{sign}{int}"),
    };
    if !plain.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')) {
        return None;
    }
    let mut v: f64 = plain.parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    if percent {
        v /= 100.0;
    }
    Some(if negative { -v } else { v })
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(String),
    /// `<A1>` or `<A1:B2>`, without the brackets
    Ref(String),
    Word(String),
    Op(&'static str),
}

fn is_ref(s: &str) -> bool {
    let cell = |c: &str| {
        let letters = c.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        letters > 0 && letters <= 3 && c.len() > letters && c[letters..].chars().all(|c| c.is_ascii_digit()) && !c[letters..].starts_with('0')
    };
    match s.split_once(':') {
        Some((a, b)) => cell(a) && cell(b),
        None => cell(s),
    }
}

fn lex(f: &str) -> Option<Vec<Tok>> {
    let cs: Vec<char> = f.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '<' {
            // A box name in brackets, else a comparison
            if let Some(e) = cs[i + 1..].iter().position(|&x| x == '>') {
                let inner: String = cs[i + 1..i + 1 + e].iter().collect();
                if is_ref(&inner) {
                    out.push(Tok::Ref(inner));
                    i += e + 2;
                    continue;
                }
            }
            match cs.get(i + 1) {
                Some('=') => {
                    out.push(Tok::Op("<="));
                    i += 2;
                }
                Some('>') => {
                    out.push(Tok::Op("<>"));
                    i += 2;
                }
                _ => {
                    out.push(Tok::Op("<"));
                    i += 1;
                }
            }
        } else if c.is_ascii_digit() || (c == '.' && cs.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(cs[s..i].iter().collect()));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let s = i;
            while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '_') {
                i += 1;
            }
            out.push(Tok::Word(cs[s..i].iter().collect::<String>().to_ascii_lowercase()));
        } else {
            let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
            let op = match two.as_str() {
                "!=" => Some(("<>", 2)),
                ">=" => Some((">=", 2)),
                "==" => Some(("=", 2)),
                _ => None,
            };
            if let Some((o, n)) = op {
                out.push(Tok::Op(o));
                i += n;
                continue;
            }
            let o = match c {
                '+' => "+",
                '-' => "-",
                '*' => "*",
                '/' => "/",
                '^' => "^",
                '(' => "(",
                ')' => ")",
                '|' => "|",
                // A semicolon between the items is not Writer's word (`|` is): LibreOffice
                // calls such a formula faulty
                ';' => "faulty",
                '=' => "=",
                '>' => ">",
                // The percent sign and the rest are not worked out
                _ => return None,
            };
            out.push(Tok::Op(o));
            i += 1;
        }
    }
    Some(out)
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
    /// The boxes and the ranges the formula names
    refs: Vec<String>,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn op(&mut self, o: &'static str) -> bool {
        if self.peek() == Some(&Tok::Op(o)) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn cmp(&mut self) -> Option<String> {
        let mut l = self.add()?;
        loop {
            let Some(Tok::Op(o)) = self.peek().cloned() else { break };
            if !matches!(o, "=" | "<>" | "<" | ">" | "<=" | ">=") {
                break;
            }
            self.i += 1;
            let r = self.add()?;
            l = format!("{l}{o}{r}");
        }
        Some(l)
    }
    fn add(&mut self) -> Option<String> {
        let mut l = self.mul()?;
        loop {
            let o = if self.op("+") { "+" } else if self.op("-") { "-" } else { break };
            let r = self.mul()?;
            l = format!("{l}{o}{r}");
        }
        Some(l)
    }
    fn mul(&mut self) -> Option<String> {
        let mut l = self.pow()?;
        loop {
            let o = if self.op("*") { "*" } else if self.op("/") { "/" } else { break };
            let r = self.pow()?;
            l = format!("{l}{o}{r}");
        }
        Some(l)
    }
    fn pow(&mut self) -> Option<String> {
        let mut l = self.unary()?;
        while self.op("^") {
            let r = self.unary()?;
            l = format!("{l}^{r}");
        }
        Some(l)
    }
    fn unary(&mut self) -> Option<String> {
        if self.op("-") {
            return Some(format!("-{}", self.unary()?));
        }
        if self.op("+") {
            return self.unary();
        }
        self.primary()
    }
    /// One operand of a function that has no brackets: a box, a range, a number or a
    /// bracketed expression
    fn operand(&mut self) -> Option<String> {
        match self.peek()?.clone() {
            Tok::Ref(r) => {
                self.i += 1;
                self.refs.push(r.to_ascii_uppercase());
                Some(r.to_ascii_uppercase())
            }
            Tok::Num(n) => {
                self.i += 1;
                Some(n)
            }
            Tok::Op("(") => {
                self.i += 1;
                let e = self.cmp()?;
                self.op(")").then(|| format!("({e})"))
            }
            _ => None,
        }
    }
    fn primary(&mut self) -> Option<String> {
        match self.peek()?.clone() {
            Tok::Num(n) => {
                self.i += 1;
                Some(n)
            }
            Tok::Ref(r) => {
                self.i += 1;
                self.refs.push(r.to_ascii_uppercase());
                Some(r.to_ascii_uppercase())
            }
            Tok::Op("(") => {
                self.i += 1;
                let e = self.cmp()?;
                self.op(")").then(|| format!("({e})"))
            }
            Tok::Word(w) => {
                self.i += 1;
                if w == "pi" {
                    return Some("PI()".into());
                }
                let name = match w.as_str() {
                    "sum" => "SUM",
                    "mean" | "average" => "AVERAGE",
                    "min" => "MIN",
                    "max" => "MAX",
                    "count" => "COUNT",
                    "product" => "PRODUCT",
                    "sqrt" => "SQRT",
                    "abs" => "ABS",
                    "sin" => "SIN",
                    "cos" => "COS",
                    "tan" => "TAN",
                    "asin" => "ASIN",
                    "acos" => "ACOS",
                    "atan" => "ATAN",
                    _ => return None,
                };
                let mut args: Vec<String> = Vec::new();
                if self.peek() == Some(&Tok::Op("(")) {
                    self.i += 1;
                    loop {
                        args.push(self.cmp()?);
                        if self.op("|") {
                            continue;
                        }
                        if self.op(")") {
                            break;
                        }
                        return None;
                    }
                    // `sum(<D1>|<C2>)<D1:C2>`: the range that stands after the brackets is what
                    // is worked out (LibreOffice sums the whole range, checked with a range
                    // that holds a cell the list leaves out)
                    if let Some(Tok::Ref(r)) = self.peek().cloned() {
                        if r.contains(':') {
                            self.i += 1;
                            self.refs.push(r.to_ascii_uppercase());
                            args = vec![r.to_ascii_uppercase()];
                        }
                    }
                } else {
                    args.push(self.operand()?);
                    while self.op("|") {
                        args.push(self.operand()?);
                    }
                }
                Some(format!("{name}({})", args.join(",")))
            }
            _ => None,
        }
    }
}

/// What becomes of a formula
#[derive(Debug, PartialEq)]
pub enum Translated {
    /// The formula in the words of the calc engine, and the boxes and ranges it names
    Calc(String, Vec<String>),
    /// A formula that LibreOffice calls faulty
    Faulty,
    /// A formula that uses something that is not worked out here
    Skip,
}

pub fn translate_full(formula: &str) -> Translated {
    let f = formula.trim();
    let f = match f.strip_prefix("ooow:") {
        Some(r) => r,
        None if f.starts_with("of:") || f.starts_with("oooc:") => return Translated::Skip,
        None => f,
    };
    let Some(t) = lex(f) else { return Translated::Skip };
    if t.contains(&Tok::Op("faulty")) {
        return Translated::Faulty;
    }
    let mut p = Parser { t, i: 0, refs: Vec::new() };
    match p.cmp() {
        Some(out) if p.i == p.t.len() => Translated::Calc(format!("={out}"), p.refs),
        _ => Translated::Skip,
    }
}

/// A formula of Writer in the words of the calc engine; `None` when it uses something that
/// is not worked out here
pub fn translate(formula: &str) -> Option<String> {
    match translate_full(formula) {
        Translated::Calc(f, _) => Some(f),
        _ => None,
    }
}

/// The place (row, box) a name like `C12` stands for
fn place(name: &str) -> Option<(usize, usize)> {
    let letters = name.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    let col = name[..letters].chars().fold(0usize, |a, c| a * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1));
    let row: usize = name[letters..].parse().ok()?;
    (col > 0 && row > 0).then_some((row - 1, col - 1))
}

/// What a formula cell gives
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Out {
    Number(f64),
    /// LibreOffice shows "** Expression is faulty **"
    Faulty,
}

/// The values of the formula cells of a table: `rows[r][c]` is the box in row `r` and place `c`
/// of the row. Returns what each formula gives, by the same indexes; a formula that is not
/// worked out here has no entry
pub fn solve(rows: &[Vec<TBox>]) -> HashMap<(usize, usize), Out> {
    use book::{Cell, Pos, Sheet, Value};
    let mut sheet = Sheet::new("");
    let mut asked: Vec<(usize, usize)> = Vec::new();
    let mut out = HashMap::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, b) in row.iter().enumerate() {
            let p = Pos::new(r as u32, c as u32);
            if let Some(f) = b.formula.as_deref() {
                match translate_full(f) {
                    Translated::Calc(t, refs) => {
                        // A box that is not in the table, or a lone name of a box that is
                        // covered by a row span, makes the formula faulty
                        let exists = |n: &str| place(n).is_some_and(|(r, c)| rows.get(r).is_some_and(|row| c < row.len()));
                        let bad = refs.iter().any(|n| match n.split_once(':') {
                            Some((a, z)) => !exists(a) || !exists(z),
                            None => !exists(n) || place(n).is_some_and(|(r, c)| rows[r][c].covered),
                        });
                        if bad {
                            out.insert((r, c), Out::Faulty);
                        } else {
                            sheet.set(p, Cell::input(&t));
                            asked.push((r, c));
                        }
                    }
                    Translated::Faulty => {
                        out.insert((r, c), Out::Faulty);
                    }
                    Translated::Skip => {}
                }
            } else if let Some(v) = b.value {
                sheet.set(p, Cell { value: Value::Number(v), ..Default::default() });
            }
        }
    }
    if asked.is_empty() {
        return out;
    }
    book::calc::recalc(&mut sheet);
    for (r, c) in asked {
        match sheet.value(Pos::new(r as u32, c as u32)) {
            Value::Number(v) if v.is_finite() => {
                out.insert((r, c), Out::Number(v));
            }
            Value::Bool(b) => {
                out.insert((r, c), Out::Number(if b { 1.0 } else { 0.0 }));
            }
            // A division by zero and the like
            Value::Error(_) => {
                out.insert((r, c), Out::Faulty);
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_formulas_become_calc_formulas() {
        let t = |f: &str| translate(f).unwrap_or_default();
        assert_eq!(t("ooow:<A1>+<B1>"), "=A1+B1");
        assert_eq!(t("ooow:sum <A1:B2>"), "=SUM(A1:B2)");
        assert_eq!(t("ooow:sum <A1:A2> / sum <B1:B2>"), "=SUM(A1:A2)/SUM(B1:B2)");
        assert_eq!(t("ooow:sum <A1:B2> * 1.5"), "=SUM(A1:B2)*1.5");
        assert_eq!(t("ooow:max(<A1>|<B1>)"), "=MAX(A1,B1)");
        assert_eq!(t("ooow:sum <A1:B2> | 2"), "=SUM(A1:B2,2)");
        assert_eq!(t("ooow:(<A1>+<B1>)*2"), "=(A1+B1)*2");
        assert_eq!(t("ooow:<A1> != 10"), "=A1<>10");
        assert_eq!(t("ooow:<A1> <= 3"), "=A1<=3");
        assert_eq!(t("<D1>+<C2>"), "=D1+C2");
        // the range after the brackets is what is summed
        assert_eq!(t("ooow:sum(<D5>|<D6>|<C7>|<C9>)<D5:C9>"), "=SUM(D5:C9)");
        assert_eq!(t("ooow:sum(<D1>|<C2>)"), "=SUM(D1,C2)");
        // not worked out
        assert!(translate("ooow:round(<A1>|2)").is_none());
        assert!(translate("of:=[.A1]+1").is_none());
        assert!(translate("ooow:7%").is_none());
    }

    #[test]
    fn a_cell_text_reads_as_a_number_the_way_writer_reads_it() {
        assert_eq!(parse_number("5"), Some(5.0));
        assert_eq!(parse_number("1,000"), Some(1000.0));
        assert_eq!(parse_number("-3"), Some(-3.0));
        assert_eq!(parse_number("7%"), Some(0.07));
        assert_eq!(parse_number("(4)"), Some(-4.0));
        assert_eq!(parse_number("1e3"), Some(1000.0));
        assert_eq!(parse_number("  8 "), Some(8.0));
        assert_eq!(parse_number("12,34"), None);
        assert_eq!(parse_number("5 abc"), None);
        assert_eq!(parse_number("€5"), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number(""), None);
    }

    #[test]
    fn formulas_use_the_other_formulas_and_skip_text() {
        let n = |v: f64| TBox { value: Some(v), ..Default::default() };
        let f = |s: &str| TBox { formula: Some(s.into()), ..Default::default() };
        let text = TBox::default();
        let rows = vec![
            vec![n(2580.0), text.clone()],
            vec![n(-1302.0), f("ooow:sum <A1:A2>")],
            vec![f("ooow:<B2>*2"), f("ooow:sum <A1:A3>")],
            vec![f("ooow:<B1>+1"), f("ooow:1/0")],
        ];
        let v = solve(&rows);
        assert_eq!(v[&(1, 1)], Out::Number(1278.0));
        assert_eq!(v[&(2, 0)], Out::Number(2556.0));
        assert_eq!(v[&(2, 1)], Out::Number(2580.0 - 1302.0 + 2556.0));
        // a text cell is zero in a calculation
        assert_eq!(v[&(3, 0)], Out::Number(1.0));
        // the division by zero, a box that is not there and a semicolon are faulty
        assert_eq!(v[&(3, 1)], Out::Faulty);
        let rows = vec![vec![n(1.0), f("ooow:<A9>"), f("ooow:min(<A1>;<A1>)"), f("ooow:<A2>")], vec![TBox { covered: true, ..Default::default() }]];
        let v = solve(&rows);
        assert_eq!((v[&(0, 1)], v[&(0, 2)], v[&(0, 3)]), (Out::Faulty, Out::Faulty, Out::Faulty));
    }
}
