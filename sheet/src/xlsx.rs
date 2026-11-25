//! xlsx(SpreadsheetML)の読み書き。
//! 読めないものは黙って落とさず `Report` に積む(ooxml と同じ作法)。
//!
//! **1枚が 6,670 行になったので持ち場で割った**(2026-08-10)。中身は
//! 1行も変えていない — 置き場だけ:
//!
//! - [`read`] xlsx を読む。原本の形をそのまま模型へ
//! - [`write`] xlsx を書く。**触っていない部品は原本から持ち越す**
//! - [`styles`] `styles.xml` の出し入れ
//! - [`theme`] `theme1.xml` の出し入れ(色の組そのものは模型の側)
//!
//! 外から見える名前(`read` `write` `write_with` `to_template` `Report`)は
//! ここに集めてある。呼ぶ側は `sheet::xlsx::…` のまま変わらない。

mod read;
/// 壊れた zip から拾う(開いて修復)
mod repair;
/// `styles.xml` — セルの書式を索引で持つ仕組み
pub mod styles;
/// `theme1.xml` の読み書き
pub mod theme;
mod write;
/// Filling an Excel template in place, the other parts as they were
pub mod patch;

pub use read::{ReadOptions, Report};
pub use repair::{salvage, Salvage};
pub use write::{to_template, write, write_with, write_with_report, WriteReport};

/// Reads an xlsx. The prefixes of newer functions (`_xlfn.XLOOKUP`) are taken off the
/// formulas, so the model holds the names that people see (`book::xlfn`).
pub fn read<R: std::io::Read + std::io::Seek>(src: R) -> Result<(book::Book, Report), String> {
    read_with(src, &ReadOptions::default())
}

/// [`read`] with [`ReadOptions`]
pub fn read_with<R: std::io::Read + std::io::Seek>(
    src: R,
    opts: &ReadOptions,
) -> Result<(book::Book, Report), String> {
    let (mut b, rep) = read::read_with(src, opts)?;
    strip_prefixes(&mut b);
    Ok((b, rep))
}

/// The formulas of the cells, of the conditional formats and of the data validations
fn strip_prefixes(b: &mut book::Book) {
    use book::xlfn::strip;
    for sh in &mut b.sheets {
        for c in sh.cells.values_mut() {
            if let Some(f) = &mut c.formula {
                if f.contains("_xl") {
                    *f = strip(f);
                }
            }
        }
        for r in &mut sh.cond {
            if let book::CondKind::Formula(f) = &mut r.kind {
                *f = strip(f);
            }
        }
        for v in &mut sh.validations {
            v.formula = strip(&v.formula);
            v.formula2 = strip(&v.formula2);
        }
    }
}

#[cfg(test)]
mod tests;

/// One sample of each picture format (for the tests of the other writers)
#[cfg(test)]
pub(crate) fn tests_picture_samples() -> Vec<(&'static str, &'static str, Vec<u8>)> {
    tests::picture_formats::samples()
}
