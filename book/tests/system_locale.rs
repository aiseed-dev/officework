//! The system locale is process-wide, so these checks have a test binary of their own.

use book::{format_value, locale_fmt, Value};

#[test]
fn a_format_without_a_locale_takes_the_separators_of_the_system() {
    let n = |x: f64, code: &str| format_value(&Value::Number(x), Some(code), false);
    // Before the application sets one: English separators
    assert_eq!(n(1234567.891, "#,##0.00"), "1,234,567.89");
    locale_fmt::set_system_locale("de_DE.UTF-8");
    assert_eq!(n(1234567.891, "#,##0.00"), "1.234.567,89");
    assert_eq!(n(0.5, "0.0%"), "50,0%");
    assert_eq!(format_value(&Value::Number(1234.5), None, false), "1234,5");
    // The locale code of an xlsx does not change them (ECMA-376 18.8.31: language, calendar and
    // number system), so a French code shows the German system's separators
    assert_eq!(n(1234567.891, "[$-40C]#,##0.00"), "1.234.567,89");
    // The locale of an ods number style does
    assert_eq!(n(1234567.891, "[LOC=40C]#,##0.00"), "1\u{a0}234\u{a0}567,89");
    assert_eq!(n(1234567.891, "[LOC=411]#,##0.00"), "1,234,567.89");
    // A date keeps its own separators, and a text format its text
    assert_eq!(n(40957.0, "yyyy.mm.dd"), "2012.02.18");
    assert_eq!(n(40957.0, "[$-409]mmmm d, yyyy"), "February 18, 2012");
    assert_eq!(format_value(&Value::Text("1.5".into()), Some("@"), false), "1.5");
    // Japanese and English systems write numbers as the code does
    locale_fmt::set_system_locale("ja_JP.UTF-8");
    assert_eq!(n(1234567.891, "#,##0.00"), "1,234,567.89");
    locale_fmt::set_system_locale("fr_FR");
    assert_eq!(n(1234.5, "#,##0.00 [$€-407]"), "1\u{a0}234,50 €");
    locale_fmt::set_system_locale("C");
    assert_eq!(n(1234.5, "#,##0.00"), "1,234.50");
}
