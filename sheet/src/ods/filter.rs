//! The filter and the sort of a database range (ODF 1.3 18.x `table:filter`,
//! `table:filter-condition`, `table:sort`), the way LibreOffice writes them:
//! `__Anonymous_Sheet_DB__N` is a sheet's own AutoFilter, a named range with
//! filter buttons is an Excel table.

use book::{FilterCol, FilterCrit, FilterOp, Pos, SheetFilter, SortKey, SortState};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::write::{esc, quote_sheet};

/// A database range of the file with the filter and sort it keeps.
pub(super) struct DbFilter {
    pub name: String,
    pub sheet: String,
    pub filter: SheetFilter,
}

fn attr(e: &BytesStart, k: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == k.as_bytes())
        .map(|a| a.unescape_value().map(|v| v.to_string()).unwrap_or_default())
}

fn op_of(o: &str) -> Option<FilterOp> {
    Some(match o {
        "=" => FilterOp::Eq,
        "!=" => FilterOp::Ne,
        ">" => FilterOp::Gt,
        ">=" => FilterOp::Ge,
        "<" => FilterOp::Lt,
        "<=" => FilterOp::Le,
        "begins-with" => FilterOp::Begins,
        "does-not-begin-with" => FilterOp::NotBegins,
        "ends-with" => FilterOp::Ends,
        "does-not-end-with" => FilterOp::NotEnds,
        "contains" => FilterOp::Contains,
        "does-not-contain" => FilterOp::NotContains,
        _ => return None,
    })
}

fn op_name(o: FilterOp) -> &'static str {
    match o {
        FilterOp::Eq => "=",
        FilterOp::Ne => "!=",
        FilterOp::Gt => ">",
        FilterOp::Ge => ">=",
        FilterOp::Lt => "<",
        FilterOp::Le => "<=",
        FilterOp::Begins => "begins-with",
        FilterOp::NotBegins => "does-not-begin-with",
        FilterOp::Ends => "ends-with",
        FilterOp::NotEnds => "does-not-end-with",
        FilterOp::Contains => "contains",
        FilterOp::NotContains => "does-not-contain",
    }
}

/// One `table:filter-condition` as read.
struct Raw {
    field: u32,
    op: String,
    value: String,
    kind: String,
    items: Vec<String>,
    /// Whether the connective around it is `or`
    or: bool,
}

/// Reads every database range of a content.xml that has a filter or a sort.
pub(super) fn parse(xml: &str) -> Vec<DbFilter> {
    let Some(i) = xml.find("<table:database-ranges") else { return vec![] };
    let end = xml[i..].find("</table:database-ranges>").map(|e| e + i).unwrap_or(xml.len());
    let mut r = Reader::from_str(&xml[i..end]);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    // The range being read: name, sheet, a, b, by_row, conditions, sort
    let mut cur: Option<(String, String, Pos, Pos, bool)> = None;
    let mut raws: Vec<Raw> = Vec::new();
    let mut or_stack: Vec<bool> = Vec::new();
    let mut keys: Vec<SortKey> = Vec::new();
    let mut case = false;
    loop {
        let ev = r.read_event_into(&mut buf);
        let (e, empty) = match &ev {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e)) => (Some(e), false),
            Ok(Event::Empty(e)) => (Some(e), true),
            _ => (None, false),
        };
        if let Some(e) = e {
            match e.name().as_ref() {
                b"table:database-range" => {
                    let addr = attr(e, "table:target-range-address").unwrap_or_default();
                    cur = super::read::filter_range(&addr).map(|(s, a, b)| {
                        (
                            attr(e, "table:name").unwrap_or_default(),
                            s,
                            a,
                            b,
                            attr(e, "table:orientation").as_deref() == Some("row"),
                        )
                    });
                    raws.clear();
                    or_stack.clear();
                    keys.clear();
                    case = false;
                    if empty {
                        cur = None;
                    }
                }
                b"table:filter-and" if !empty => or_stack.push(false),
                b"table:filter-or" if !empty => or_stack.push(true),
                b"table:filter-condition" => {
                    raws.push(Raw {
                        field: attr(e, "table:field-number").and_then(|v| v.parse().ok()).unwrap_or(0),
                        op: attr(e, "table:operator").unwrap_or_else(|| "=".into()),
                        value: attr(e, "table:value").unwrap_or_default(),
                        kind: attr(e, "loext:data-type").or_else(|| attr(e, "table:data-type")).unwrap_or_default(),
                        items: vec![],
                        or: or_stack.last().copied().unwrap_or(false),
                    });
                }
                b"table:filter-set-item" => {
                    if let (Some(c), Some(v)) = (raws.last_mut(), attr(e, "table:value")) {
                        c.items.push(v);
                    }
                }
                b"table:sort" => case = attr(e, "table:case-sensitive").as_deref() == Some("true"),
                b"table:sort-by" => {
                    if let Some(f) = attr(e, "table:field-number").and_then(|v| v.parse::<u32>().ok()) {
                        let by_row = cur.as_ref().is_some_and(|c| c.4);
                        let base = cur.as_ref().map(|c| if by_row { c.2.row } else { c.2.col }).unwrap_or(0);
                        keys.push(SortKey {
                            index: base + f,
                            desc: attr(e, "table:order").as_deref() == Some("descending"),
                        });
                    }
                }
                _ => {}
            }
        } else if let Ok(Event::End(e)) = &ev {
            match e.name().as_ref() {
                b"table:filter-and" | b"table:filter-or" => {
                    or_stack.pop();
                }
                b"table:database-range" => {
                    if let Some((name, sheet, a, b, by_row)) = cur.take() {
                        let cols = columns(&raws, a.col);
                        let sort = (!keys.is_empty()).then(|| SortState {
                            a,
                            b,
                            keys: std::mem::take(&mut keys),
                            case_sensitive: case,
                            by_row,
                        });
                        if !cols.is_empty() || sort.is_some() {
                            out.push(DbFilter { name, sheet, filter: SheetFilter { a, b, cols, sort } });
                        }
                    }
                }
                _ => {}
            }
        }
        buf.clear();
    }
    out
}

/// The filter of each column out of the flat list of conditions.
fn columns(raws: &[Raw], first_col: u32) -> Vec<FilterCol> {
    let mut fields: Vec<u32> = raws.iter().map(|c| c.field).collect();
    fields.dedup();
    fields.sort_unstable();
    fields.dedup();
    let mut out = Vec::new();
    for f in fields {
        let cs: Vec<&Raw> = raws.iter().filter(|c| c.field == f).collect();
        let first = cs[0];
        let crit = match first.op.as_str() {
            "top values" | "bottom values" | "top percent" | "bottom percent" => FilterCrit::Top10 {
                top: first.op.starts_with("top"),
                count: first.value.parse::<f64>().unwrap_or(10.0) as u32,
                percent: first.op.ends_with("percent"),
            },
            _ if first.kind == "text-color" || first.kind == "background-color" => FilterCrit::Color {
                font: first.kind == "text-color",
                rgb: first.value.strip_prefix('#').map(|h| h.to_ascii_uppercase()),
            },
            "=" if !first.items.is_empty() => {
                let blank = first.items.iter().any(|v| v.is_empty());
                FilterCrit::Values { shown: first.items.iter().filter(|v| !v.is_empty()).cloned().collect(), blank }
            }
            _ => {
                let mut it = cs.iter().filter_map(|c| op_of(&c.op).map(|o| (o, c.value.clone(), c.or)));
                let Some(a) = it.next() else { continue };
                let b = it.next();
                FilterCrit::Custom { a: (a.0, a.1), and: b.as_ref().is_none_or(|b| !b.2), b: b.map(|b| (b.0, b.1)) }
            }
        };
        out.push(FilterCol { col: first_col + f, crit });
    }
    out
}

/// The `table:filter` and `table:sort` children of a database range, with the attributes the
/// range itself takes (`table:orientation`). Returns (attributes, children).
pub(super) fn write_parts(f: &SheetFilter) -> (String, String) {
    let mut attrs = String::new();
    let mut inner = String::new();
    if !f.cols.is_empty() {
        let mut conds = String::new();
        let num = |v: &str| if v.trim().parse::<f64>().is_ok() { r#" table:data-type="number""# } else { "" };
        for c in &f.cols {
            let field = c.col.saturating_sub(f.a.col);
            let one = |op: &str, v: &str, extra: &str, kids: &str| {
                let tag = format!(
                    r#"<table:filter-condition{extra} table:value="{}" table:operator="{}" table:field-number="{field}""#,
                    esc(v),
                    esc(op)
                );
                if kids.is_empty() { format!("{tag}/>") } else { format!("{tag}>{kids}</table:filter-condition>") }
            };
            match &c.crit {
                FilterCrit::Values { shown, blank } => {
                    let mut kids: String = shown
                        .iter()
                        .map(|v| format!(r#"<table:filter-set-item table:value="{}"/>"#, esc(v)))
                        .collect();
                    if *blank {
                        kids.push_str(r#"<table:filter-set-item table:value=""/>"#);
                    }
                    let first = shown.first().map(String::as_str).unwrap_or("");
                    conds.push_str(&one("=", first, "", &kids));
                }
                FilterCrit::Custom { a, b, and } => {
                    let c1 = one(op_name(a.0), &a.1, num(&a.1), "");
                    match b {
                        None => conds.push_str(&c1),
                        Some(b) => {
                            let c2 = one(op_name(b.0), &b.1, num(&b.1), "");
                            if *and {
                                conds.push_str(&c1);
                                conds.push_str(&c2);
                            } else {
                                conds.push_str(&format!("<table:filter-or>{c1}{c2}</table:filter-or>"));
                            }
                        }
                    }
                }
                FilterCrit::Top10 { top, count, percent } => {
                    let op = format!("{} {}", if *top { "top" } else { "bottom" }, if *percent { "percent" } else { "values" });
                    conds.push_str(&one(&op, &count.to_string(), r#" table:data-type="number""#, ""));
                }
                // ODF has no above/below average filter: the rows it hid stay hidden
                FilterCrit::Average { .. } => {}
                FilterCrit::Color { font, rgb } => {
                    let kind = if *font { "text-color" } else { "background-color" };
                    let v = rgb.as_ref().map(|r| format!("#{r}")).unwrap_or_else(|| if *font { "#000000".into() } else { "transparent".into() });
                    conds.push_str(&one("=", &v, &format!(r#" loext:data-type="{kind}""#), ""));
                }
            }
        }
        inner.push_str(&format!("<table:filter><table:filter-and>{conds}</table:filter-and></table:filter>"));
    }
    if let Some(s) = &f.sort {
        if s.by_row {
            attrs.push_str(r#" table:orientation="row""#);
        }
        let base = if s.by_row { s.a.row } else { s.a.col };
        inner.push_str(&format!(
            r#"<table:sort table:bind-styles-to-content="false"{}>"#,
            if s.case_sensitive { r#" table:case-sensitive="true""# } else { "" }
        ));
        for k in &s.keys {
            inner.push_str(&format!(
                r#"<table:sort-by table:field-number="{}" table:data-type="automatic" table:order="{}"/>"#,
                k.index.saturating_sub(base),
                if k.desc { "descending" } else { "ascending" }
            ));
        }
        inner.push_str("</table:sort>");
    }
    (attrs, inner)
}

/// The anonymous database range that holds a sheet's own AutoFilter.
pub(super) fn sheet_range_xml(index: usize, sheet: &str, f: &SheetFilter) -> String {
    let q = quote_sheet(sheet);
    let (attrs, inner) = write_parts(f);
    format!(
        r#"<table:database-range table:name="__Anonymous_Sheet_DB__{index}" table:target-range-address="{}" table:display-filter-buttons="true"{attrs}>{inner}</table:database-range>"#,
        esc(&format!("{q}.{}:{q}.{}", f.a.a1(), f.b.a1()))
    )
}
