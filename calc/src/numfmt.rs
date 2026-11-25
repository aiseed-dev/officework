//! The number format codes behind Euro-Office's Number Format dialog (FormatSettingsDialog.js).
//!
//! A category (General, Number, Scientific, Accounting, Currency, Date, Time, Percentage,
//! Fraction, Text, Custom) with its options (decimals, 1000 separator, symbol, negative
//! numbers, type) makes one format code of ECMA-376 18.8.30 (`numFmt` formatCode). The
//! functions here build the codes, and [`classify`] goes the other way: from the code of a
//! cell to the category and options that make it, or Custom when none does.

/// The categories, in the order of the category list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cat {
    General,
    Number,
    Scientific,
    Accounting,
    Currency,
    Date,
    Time,
    Percent,
    Fraction,
    Text,
    Custom,
}

pub(crate) const CATS: [Cat; 11] = [
    Cat::General,
    Cat::Number,
    Cat::Scientific,
    Cat::Accounting,
    Cat::Currency,
    Cat::Date,
    Cat::Time,
    Cat::Percent,
    Cat::Fraction,
    Cat::Text,
    Cat::Custom,
];

impl Cat {
    /// The label in the category list
    pub(crate) fn label(self) -> &'static str {
        match self {
            Cat::General => ui::t!("nf_general"),
            Cat::Number => ui::t!("nf_number"),
            Cat::Scientific => ui::t!("nf_scientific"),
            Cat::Accounting => ui::t!("nf_accounting"),
            Cat::Currency => ui::t!("nf_currency"),
            Cat::Date => ui::t!("nf_date"),
            Cat::Time => ui::t!("nf_time"),
            Cat::Percent => ui::t!("nf_percentage"),
            Cat::Fraction => ui::t!("nf_fraction"),
            Cat::Text => ui::t!("nf_text"),
            Cat::Custom => ui::t!("nf_custom"),
        }
    }
    pub(crate) fn has_decimal(self) -> bool {
        matches!(self, Cat::Number | Cat::Scientific | Cat::Accounting | Cat::Currency | Cat::Percent)
    }
    pub(crate) fn has_negative(self) -> bool {
        matches!(self, Cat::Number | Cat::Accounting | Cat::Currency)
    }
    pub(crate) fn has_separator(self) -> bool {
        self == Cat::Number
    }
    pub(crate) fn has_symbols(self) -> bool {
        matches!(self, Cat::Accounting | Cat::Currency)
    }
    pub(crate) fn has_type(self) -> bool {
        matches!(self, Cat::Date | Cat::Time | Cat::Fraction)
    }
}

/// The options of a category.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Opts {
    pub(crate) decimals: usize,
    pub(crate) separator: bool,
    /// The currency symbol ("" for none)
    pub(crate) symbol: String,
}

fn zeros(decimals: usize) -> String {
    if decimals == 0 { String::new() } else { format!(".{}", "0".repeat(decimals)) }
}

/// The codes of the "Format" (negative numbers) list of Number, Currency and Accounting.
pub(crate) fn negatives(cat: Cat, o: &Opts) -> Vec<String> {
    let z = zeros(o.decimals);
    match cat {
        Cat::Number => {
            let base = format!("{}{z}", if o.separator { "#,##0" } else { "0" });
            vec![
                base.clone(),
                format!("{base};[Red]\\-{base}"),
                format!("{base}_);\\({base}\\)"),
                format!("{base}_);[Red]\\({base}\\)"),
            ]
        }
        Cat::Currency => {
            let num = format!("#,##0{z}");
            let b = if o.symbol.is_empty() { num } else { format!("\"{}\"{num}", o.symbol) };
            vec![
                b.clone(),
                format!("{b};[Red]\\-{b}"),
                format!("{b}_);\\({b}\\)"),
                format!("{b}_);[Red]\\({b}\\)"),
            ]
        }
        Cat::Accounting => {
            let num = format!("#,##0{z}");
            let sym = if o.symbol.is_empty() { String::new() } else { format!("\"{}\"", o.symbol) };
            let fill = format!("_({sym}* ");
            let dashes = if o.decimals == 0 { "?".to_string() } else { "??".to_string() };
            vec![format!(
                "{fill}{num}_);{fill}\\({num}\\);{fill}\"-\"{dashes}_);_(@_)"
            )]
        }
        _ => vec![],
    }
}

/// The code of a category without a list of types or negatives (the first of the list
/// otherwise).
pub(crate) fn code_for(cat: Cat, o: &Opts) -> Option<String> {
    match cat {
        Cat::General => None,
        Cat::Number | Cat::Currency | Cat::Accounting => negatives(cat, o).into_iter().next(),
        Cat::Scientific => Some(format!("0{}E+00", zeros(o.decimals))),
        Cat::Percent => Some(format!("0{}%", zeros(o.decimals))),
        Cat::Text => Some("@".into()),
        Cat::Date | Cat::Time | Cat::Fraction => types(cat).into_iter().next().map(|t| t.1),
        Cat::Custom => None,
    }
}

/// The "Format" list of Date, Time and Fraction: (label, code). An empty label means the label
/// is the code drawn with a sample.
pub(crate) fn types(cat: Cat) -> Vec<(&'static str, String)> {
    let n = book::datetime_names::names(ui::language());
    let tag = format!("[$-{:x}]", n.lcid);
    match cat {
        Cat::Date => vec![
            ("", format!("{tag}{}", n.short_date)),
            ("", format!("{tag}{}", n.long_date)),
            ("", "yyyy/m/d".to_string()),
            ("", "yyyy-mm-dd".to_string()),
            ("", format!("{tag}d-mmm-yy")),
            ("", format!("{tag}d-mmm")),
            ("", format!("{tag}mmm-yy")),
            ("", format!("{tag}mmmm yyyy")),
            ("", format!("{tag}mmmm d, yyyy")),
            ("", "m/d".to_string()),
            ("", format!("{tag}dddd")),
        ],
        Cat::Time => vec![
            ("", "h:mm".to_string()),
            ("", "h:mm:ss".to_string()),
            ("", "h:mm AM/PM".to_string()),
            ("", "h:mm:ss AM/PM".to_string()),
            ("", "[h]:mm:ss".to_string()),
            ("", "mm:ss".to_string()),
            ("", "mm:ss.0".to_string()),
            ("", "yyyy/m/d h:mm".to_string()),
        ],
        Cat::Fraction => vec![
            (ui::t!("nf_upto1"), "# ?/?".to_string()),
            (ui::t!("nf_upto2"), "# ??/??".to_string()),
            (ui::t!("nf_upto3"), "# ???/???".to_string()),
            (ui::t!("nf_as2"), "# ?/2".to_string()),
            (ui::t!("nf_as4"), "# ?/4".to_string()),
            (ui::t!("nf_as8"), "# ?/8".to_string()),
            (ui::t!("nf_as16"), "# ??/16".to_string()),
            (ui::t!("nf_as10"), "# ?/10".to_string()),
            (ui::t!("nf_as100"), "# ??/100".to_string()),
        ],
        _ => vec![],
    }
}

/// The codes the Custom list starts with (the built-in formats of ECMA-376 18.8.30 that have
/// a code of their own, plus the common currency forms).
pub(crate) fn custom_codes() -> Vec<String> {
    [
        "General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00", "##0.0E+0",
        "# ?/?", "# ??/??", "m/d/yyyy", "d-mmm-yy", "d-mmm", "mmm-yy", "h:mm AM/PM",
        "h:mm:ss AM/PM", "h:mm", "h:mm:ss", "m/d/yyyy h:mm", "#,##0_);(#,##0)",
        "#,##0_);[Red](#,##0)", "#,##0.00_);(#,##0.00)", "#,##0.00_);[Red](#,##0.00)",
        "mm:ss", "[h]:mm:ss", "mm:ss.0", "@", "yyyy/m/d", "yyyy-mm-dd",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// What a code is, in the terms of the dialog.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Class {
    pub(crate) cat: Cat,
    pub(crate) opts: Opts,
    /// Which entry of the negatives list or of the types list the code is
    pub(crate) pick: usize,
}

/// Finds the category and the options that make `code`; Custom when none does.
pub(crate) fn classify(code: Option<&str>, symbols: &[String]) -> Class {
    let plain = Opts { decimals: 2, separator: false, symbol: String::new() };
    let Some(code) = code.map(str::trim).filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("general")) else {
        return Class { cat: Cat::General, opts: plain, pick: 0 };
    };
    if code == "@" {
        return Class { cat: Cat::Text, opts: plain, pick: 0 };
    }
    for cat in [Cat::Number, Cat::Scientific, Cat::Percent, Cat::Currency, Cat::Accounting] {
        let syms: Vec<String> = if cat.has_symbols() { symbols.to_vec() } else { vec![String::new()] };
        for symbol in &syms {
            for decimals in 0..=15usize {
                for separator in [false, true] {
                    if separator && !cat.has_separator() {
                        continue;
                    }
                    let o = Opts { decimals, separator, symbol: symbol.clone() };
                    let list = if cat.has_negative() { negatives(cat, &o) } else { code_for(cat, &o).into_iter().collect() };
                    if let Some(i) = list.iter().position(|c| c == code) {
                        return Class { cat, opts: o, pick: i };
                    }
                }
            }
        }
    }
    for cat in [Cat::Date, Cat::Time, Cat::Fraction] {
        if let Some(i) = types(cat).iter().position(|t| t.1 == code) {
            return Class { cat, opts: plain, pick: i };
        }
    }
    Class { cat: Cat::Custom, opts: plain, pick: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(v: f64, code: &str) -> String {
        book::format_value(&book::Value::Number(v), Some(code), false)
    }

    #[test]
    fn number_codes_draw() {
        let o = Opts { decimals: 2, separator: true, symbol: String::new() };
        let l = negatives(Cat::Number, &o);
        assert_eq!(l[0], "#,##0.00");
        assert_eq!(show(-1234.5, &l[0]), "-1,234.50");
        assert_eq!(show(-1234.5, &l[2]), "(1,234.50)");
        assert_eq!(show(1234.5, &l[2]).trim_end(), "1,234.50");
    }

    #[test]
    fn classify_finds_the_options() {
        let syms: Vec<String> = ["¥", "$", "€"].iter().map(|s| s.to_string()).collect();
        let o = Opts { decimals: 3, separator: true, symbol: String::new() };
        let code = negatives(Cat::Number, &o)[2].clone();
        let c = classify(Some(&code), &syms);
        assert_eq!((c.cat, c.opts.decimals, c.opts.separator, c.pick), (Cat::Number, 3, true, 2));
        let o = Opts { decimals: 0, separator: false, symbol: "€".into() };
        let code = negatives(Cat::Currency, &o)[1].clone();
        let c = classify(Some(&code), &syms);
        assert_eq!((c.cat, c.opts.symbol.as_str(), c.pick), (Cat::Currency, "€", 1));
        assert_eq!(classify(None, &syms).cat, Cat::General);
        assert_eq!(classify(Some("0.0%"), &syms).cat, Cat::Percent);
        assert_eq!(classify(Some("[Red]0;0"), &syms).cat, Cat::Custom);
    }

    #[test]
    fn every_code_draws_something() {
        let syms: Vec<String> = vec!["$".into()];
        for cat in CATS {
            let o = Opts { decimals: 2, separator: true, symbol: "$".into() };
            let mut codes: Vec<String> = negatives(cat, &o);
            codes.extend(types(cat).into_iter().map(|t| t.1));
            codes.extend(code_for(cat, &o));
            for c in codes {
                let s = show(1234.5678, &c);
                assert!(!s.is_empty(), "{c}");
                assert_eq!(classify(Some(&c), &syms).cat == Cat::Custom, false, "{c}");
            }
        }
    }
}
