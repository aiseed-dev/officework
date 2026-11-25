//! Checks of the `_xlfn.` prefixes against Excel.
//!
//!     cargo run -p sheet --example xlfn_probe -- make out.xlsx    # a workbook that uses newer functions
//!     cargo run -p sheet --example xlfn_probe -- dump in.xlsx     # formulas and recalculated values of a file
//!
//! `make` writes the workbook through the normal writer; open it in Excel and see whether it opens without
//! repair and whether every cell computes. `dump` reads a file (for example one that Excel saved) and prints
//! the formula text and the value of each formula cell.
use book::{Book, Cell, CondKind, CondLook, CondRule, Pos, Value};
use std::fs::File;
use std::io::BufWriter;

const FORMULAS: &[&str] = &[
    "XLOOKUP(4,A1:A5,B1:B5)",
    "CONCAT(B1,B2)",
    "IFS(A1>2,\"big\",TRUE,\"small\")",
    "TEXTJOIN(\",\",TRUE,B1:B5)",
    "STDEV.S(A1:A5)",
    "T.TEST(A1:A5,F1:F5,2,2)",
    "SUM(FILTER(A1:A5,A1:A5>2))",
    "SUM(SORT(A1:A5))",
    "SUM(UNIQUE(A1:A5))",
    "LET(x,5,x*2)",
    "XMATCH(4,A1:A5)",
    "SWITCH(A1,3,\"three\",\"other\")",
    "MAXIFS(A1:A5,A1:A5,\"<5\")",
    "MINIFS(A1:A5,A1:A5,\">1\")",
    "NETWORKDAYS.INTL(DATE(2026,11,2),DATE(2026,11,20),1)",
    "FORECAST.ETS(6,A1:A5,G1:G5)",
    "FORECAST.ETS.CONFINT(6,A1:A5,G1:G5)",
    "FORECAST.ETS.SEASONALITY(A1:A5,G1:G5)",
    "FORECAST.ETS.STAT(A1:A5,G1:G5,1)",
    "FORECAST.LINEAR(6,A1:A5,G1:G5)",
    "WORKDAY.INTL(DATE(2026,11,2),5,1)",
    "IFNA(NA(),0)",
    "XOR(TRUE,FALSE)",
    "DAYS(DATE(2026,11,20),DATE(2026,11,2))",
    "RANK.EQ(3,A1:A5)",
    "NORM.DIST(0.5,0,1,TRUE)",
    "CEILING.MATH(4.2)",
    "AGGREGATE(9,6,A1:A5)",
    "UNICHAR(65)",
    "SEQUENCE(2,2)",
    "ISOWEEKNUM(DATE(2026,11,20))",
    "PERCENTILE.INC(A1:A5,0.5)",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut a = std::env::args().skip(1);
    let (mode, path) = (a.next().expect("make or dump"), a.next().expect("file"));
    match mode.as_str() {
        "make" => {
            let mut b = Book::new();
            b.sheets[0].name = "Sheet1".into();
            let s = &mut b.sheets[0];
            for (i, (n, t)) in [(3.0, "c"), (1.0, "a"), (4.0, "d"), (1.0, "a"), (5.0, "e")].iter().enumerate() {
                s.set(Pos::new(i as u32, 0), Cell::input(&n.to_string()));
                s.set(Pos::new(i as u32, 1), Cell::input(t));
                s.set(Pos::new(i as u32, 5), Cell::input(&(n + 1.0 + i as f64).to_string()));
                s.set(Pos::new(i as u32, 6), Cell::input(&(i + 1).to_string()));
            }
            for (i, f) in FORMULAS.iter().enumerate() {
                s.set(Pos::new(i as u32, 8), Cell { formula: Some((*f).to_string()), value: Value::Empty, ..Default::default() });
            }
            let p = Pos::parse("A1").unwrap();
            let q = Pos::parse("A5").unwrap();
            s.cond.push(CondRule {
                range: (p, q),
                kind: CondKind::Formula("XLOOKUP(A1,A1:A5,A1:A5)>2".into()),
                look: CondLook { fill: Some("FFFF00".into()), ..Default::default() },
            });
            s.validations.push(book::Validation {
                kind: "custom".into(),
                formula: "IFS(K1>0,TRUE,TRUE,FALSE)".into(),
                ..book::Validation::list((Pos::parse("K1").unwrap(), Pos::parse("K3").unwrap()), String::new())
            });
            sheet::xlsx::write(&b, BufWriter::new(File::create(&path)?))?;
            println!("written {path}");
        }
        "dyn" => {
            // Dynamic-array formulas (spills), a one-value UNIQUE, a legacy CSE formula and plain formulas
            let mut b = Book::new();
            b.sheets[0].name = "Sheet1".into();
            let s = &mut b.sheets[0];
            for (i, n) in [3.0, 1.0, 4.0, 1.0, 5.0].iter().enumerate() {
                s.set(Pos::new(i as u32, 0), Cell::input(&n.to_string()));
            }
            for (at, f) in [("C1", "SEQUENCE(2,2)"), ("F1", "FILTER(A1:A5,A1:A5>2)"), ("H1", "UNIQUE(A1:A1)"),
                            ("I1", "SORT(A1:A5)"), ("K1", "SUM(A1:A5)"), ("K2", "A1*2"),
                            ("O1", "SUM(FILTER(A1:A5,A1:A5>2))"), ("P1", "SEQUENCE(1,1)")] {
                s.set(Pos::parse(at).unwrap(), Cell { formula: Some(f.to_string()), value: Value::Empty, ..Default::default() });
            }
            s.set(Pos::parse("M1").unwrap(), Cell { formula: Some("SUM(A1:A5*A1:A5)".into()), value: Value::Empty, ..Default::default() });
            s.cse.insert(Pos::parse("M1").unwrap(), (1, 1));
            book::calc::recalc_all(&mut b);
            println!("spills: {:?}", b.sheets[0].spills);
            sheet::xlsx::write(&b, BufWriter::new(File::create(&path)?))?;
            println!("written {path}");
        }
        "dump" => {
            let (mut b, _) = sheet::xlsx::read(File::open(&path)?)?;
            book::calc::recalc_all(&mut b);
            for s in &b.sheets {
                let mut cells: Vec<_> = s.cells.iter().filter(|(_, c)| c.formula.is_some()).collect();
                cells.sort_by_key(|(p, _)| (p.col, p.row));
                for (p, c) in cells {
                    println!("{}\t{}\t{}", p.a1(), c.formula.clone().unwrap_or_default(), c.value.display());
                }
                println!("spills\t{:?}\tcse\t{:?}", s.spills, s.cse);
                for r in &s.cond {
                    println!("cond\t{:?}", r.kind);
                }
                for v in &s.validations {
                    println!("validation\t{}", v.formula);
                }
            }
        }
        _ => panic!("make or dump"),
    }
    Ok(())
}
