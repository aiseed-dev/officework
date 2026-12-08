//! **表のセルの見えを決める1本。** SEKKEI「層は6つ」の表で、
//! 「見え」の層は紙面側が `kumihan::layout`、**格子側は無い**と書いてあった
//! 穴がここ。画面(`calc/src/view.rs`)と紙(`paper/src/grid.rs`)は
//! どちらもこの関数を通し、**同じ規則で同じ答え**を得る。
//!
//! 2026-08-14 まで、条件付き書式の当てはめは画面と紙の2箇所に写して
//! 書かれていた。写しは揃わない — 実際、画面は 39 行あってデータバーも
//! カラースケールもアイコンも描くのに、紙は 11 行で塗り・文字色・太字だけ
//! だった。**同じブックが画面と紙で違って見えていた**(SEKKEI の
//! 「builder と無関係に壊れている物」がこれ)。
//!
//! ここは**何を描くかを決めるだけ**で、描きはしない。GPUI の div も
//! printpdf の Rect もここには出てこない — だから画面と紙の両方から呼べる。

use book::{CondAux, CondKind, CondRule, Value};
use book::Pos;

/// 条件付き書式が、あるセル1つについて決めたこと。
///
/// 飾りが `Option<bool>` なのは [`kumihan::book::CondLook`] と同じ三択だから —
/// **`None` は「触らない」**(セル自身の書式のまま)で、`Some(false)` だけが外す。
/// `bool` に潰すと、元から太字のセルが規則に当たった途端に細くなる。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CondResolved {
    /// 塗り RRGGBB。**カラースケールの色もここに入る** — 描く側から見れば
    /// どちらも「このセルの塗り」で、区別する必要が無い
    pub fill: Option<String>,
    /// 文字色 RRGGBB
    pub color: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    /// データバー(0〜1 の長さ, 棒の色 RRGGBB)。文字の下に敷く
    pub bar: Option<(f64, String)>,
    /// アイコン(出す字, 色 RRGGBB)
    pub icon: Option<(&'static str, &'static str)>,
    /// The bar's lengths at its lowest and highest point, as shares of the cell's width
    /// (`minLength` and `maxLength`); `None` is Excel's 10% and 90%
    pub bar_lens: Option<(f64, f64)>,
    /// A bar of one colour, not fading to white (`gradient="0"` of the Excel 2010 extension)
    pub bar_solid: bool,
    /// A bar or an icon set that shows no value (`showValue="0"`): the cell's text is not drawn
    pub hide_value: bool,
}

/// アイコンセットの3段の色。信号の並び(下=赤・中=黄・上=緑)。
const ICON_LOW: &str = "C62828";
const ICON_MID: &str = "E6A700";
const ICON_HIGH: &str = "2E7D32";

/// 物差しの値(0〜1)を3段のアイコンにする。
///
/// 名前に `Arrow` を含むセットは矢印、それ以外は信号の丸。**xlsx の
/// iconSet は 20 種類以上あるが、描き分けられるのはこの2系統だけ** —
/// 「並べるのは画面で描き分けられる物だけ」(柄を18種→6種に絞ったのと同じ線)。
/// 3段より細かいセット(4段・5段)も3段に丸める。**丸めたことは見れば
/// 分かる**(矢印の向きが3つしかない)ので、黙って別の物を描くよりは良い
pub fn icon_of(set: &str, t: f64) -> (&'static str, &'static str) {
    let arrows = set.contains("Arrow");
    if t < 1.0 / 3.0 {
        (if arrows { "↓" } else { "●" }, ICON_LOW)
    } else if t < 2.0 / 3.0 {
        (if arrows { "→" } else { "●" }, ICON_MID)
    } else {
        (if arrows { "↑" } else { "●" }, ICON_HIGH)
    }
}

/// **The length of a data bar, as a share of the cell's width**, from its
/// place in the range (0 to 1). ECMA-376 Part 1, 18.3.1.28: minLength +
/// place × (maxLength − minLength), by default 10% and 90%. The screen and
/// the paper both draw with this
pub fn bar_share(t: f64) -> f64 {
    bar_share_in(t, None)
}

/// [`bar_share`] with the lengths of the rule (`minLength`, `maxLength`) when it has its own
pub fn bar_share_in(t: f64, lens: Option<(f64, f64)>) -> f64 {
    let (lo, hi) = lens.unwrap_or((0.1, 0.9));
    lo + (hi - lo) * t.clamp(0.0, 1.0)
}

/// How far in from the cell's left edge, top and bottom a data bar is
/// drawn, in points. ECMA-376 gives no measure, so this is Excel's
/// (16.0.20430, 2026-10-13). The screen and the paper both draw with this
pub const BAR_INSET_PT: f64 = 1.9;

/// Decides what conditional formatting does to this cell.
///
/// `prep` is the list of (rule, preparation) pairs made once before drawing.
/// [`CondRule::aux`] takes statistics over the range, so it is not made
/// again for each cell.
///
/// **The later rule wins.** The xlsx `priority` is sorted when the file is
/// read, and this keeps the order as it is. When a rule that applies has no
/// fill, the fill is left alone and the earlier rule's answer stays. This is
/// the same idea as the three choices of `CondLook`
pub fn resolve_cond(prep: &[(CondRule, CondAux)], p: Pos, v: &Value) -> CondResolved {
    let mut out = CondResolved::default();
    for (rule, aux) in prep {
        if rule.hits(p, v, aux) {
            let lk = &rule.look;
            if let Some(f) = &lk.fill {
                out.fill = Some(f.clone());
            }
            if let Some(c) = &lk.color {
                out.color = Some(c.clone());
            }
            out.bold = lk.bold.or(out.bold);
            out.italic = lk.italic.or(out.italic);
            out.underline = lk.underline.or(out.underline);
            out.strike = lk.strike.or(out.strike);
        }
        // バー/スケール/アイコンは「当たり外れ」ではなく物差し。
        // hits() は必ず false を返すので、上とは排他になっている
        if let Some(t) = rule.scalar(p, v, aux) {
            match rule.kind.visual().unwrap_or(&rule.kind) {
                CondKind::Bar(c) => {
                    out.bar = Some((t, c.clone()));
                    let o = &rule.look.opts;
                    out.bar_lens = (o.min_len.is_some() || o.max_len.is_some()).then(|| o.bar_lens());
                    out.hide_value = o.hide_value;
                    out.bar_solid = o.bar.as_ref().is_some_and(|b| b.solid);
                }
                CondKind::Scale(..) => {
                    if let Some(c) = rule.scale_color(t) {
                        out.fill = Some(c);
                    }
                }
                CondKind::Icons(name) => {
                    // A reversed set puts the icons in the opposite order (reverse="1")
                    let o = &rule.look.opts;
                    out.icon = Some(icon_of(name, if o.reverse { 1.0 - t } else { t }));
                    out.hide_value = o.hide_value;
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use book::{Cell, CondLook, CondOp, Sheet};

    fn sheet_with(vals: &[(u32, f64)]) -> Sheet {
        let mut s = Sheet::default();
        for (r, x) in vals {
            s.set(Pos::new(*r, 0), Cell { value: Value::Number(*x), ..Default::default() });
        }
        s
    }

    fn prep(s: &Sheet, rules: Vec<CondRule>) -> Vec<(CondRule, CondAux)> {
        rules.into_iter().map(|r| { let a = r.aux(s); (r, a) }).collect()
    }

    fn rule(kind: CondKind, look: CondLook) -> CondRule {
        CondRule { range: (Pos::new(0, 0), Pos::new(3, 0)), kind, look }
    }

    #[test]
    fn fill_and_font_colour_apply() {
        let s = sheet_with(&[(0, 5.0), (1, 50.0)]);
        let p = prep(&s, vec![rule(
            CondKind::Cmp(CondOp::Gt, 10.0),
            CondLook { fill: Some("FF0000".into()), color: Some("FFFFFF".into()), ..Default::default() },
        )]);
        assert_eq!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(5.0)).fill, None, "当たらない値に塗りが付いた");
        let hit = resolve_cond(&p, Pos::new(1, 0), &Value::Number(50.0));
        assert_eq!(hit.fill.as_deref(), Some("FF0000"));
        assert_eq!(hit.color.as_deref(), Some("FFFFFF"));
    }

    #[test]
    fn untouched_decoration_stays_as_it_was() {
        // look が bold を持たない規則に当たっても、bold は None のまま。
        // ここが Some(false) になると、元から太字のセルが細くなる
        let s = sheet_with(&[(0, 50.0)]);
        let p = prep(&s, vec![rule(
            CondKind::Cmp(CondOp::Gt, 10.0),
            CondLook { fill: Some("FF0000".into()), ..Default::default() },
        )]);
        assert_eq!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(50.0)).bold, None);
    }

    #[test]
    fn a_later_rule_wins() {
        let s = sheet_with(&[(0, 50.0)]);
        let p = prep(&s, vec![
            rule(CondKind::Cmp(CondOp::Gt, 10.0), CondLook { fill: Some("FF0000".into()), ..Default::default() }),
            rule(CondKind::Cmp(CondOp::Gt, 20.0), CondLook { fill: Some("00FF00".into()), ..Default::default() }),
        ]);
        assert_eq!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(50.0)).fill.as_deref(), Some("00FF00"));
    }

    #[test]
    fn a_rule_that_misses_does_not_clear_the_earlier_answer() {
        let s = sheet_with(&[(0, 15.0)]);
        let p = prep(&s, vec![
            rule(CondKind::Cmp(CondOp::Gt, 10.0), CondLook { fill: Some("FF0000".into()), ..Default::default() }),
            rule(CondKind::Cmp(CondOp::Gt, 20.0), CondLook { fill: Some("00FF00".into()), ..Default::default() }),
        ]);
        assert_eq!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(15.0)).fill.as_deref(), Some("FF0000"));
    }

    #[test]
    fn a_data_bar_is_the_position_within_the_range() {
        let s = sheet_with(&[(0, 0.0), (1, 5.0), (2, 10.0)]);
        let p = prep(&s, vec![rule(CondKind::Bar("638EC6".into()), CondLook::default())]);
        let (t, c) = resolve_cond(&p, Pos::new(1, 0), &Value::Number(5.0)).bar.expect("棒が出ない");
        assert!((t - 0.5).abs() < 1e-9, "真ん中の値が {t}");
        assert_eq!(c, "638EC6");
        assert_eq!(resolve_cond(&p, Pos::new(2, 0), &Value::Number(10.0)).bar.unwrap().0, 1.0);
    }

    #[test]
    fn a_colour_scale_comes_back_as_a_fill() {
        // 描く側から見れば「このセルの塗り」— バーと違って別の欄にしない
        let s = sheet_with(&[(0, 0.0), (1, 10.0)]);
        let p = prep(&s, vec![rule(
            CondKind::Scale("FF0000".into(), None, "00FF00".into()),
            CondLook::default(),
        )]);
        assert!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(0.0)).fill.is_some());
        assert!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(0.0)).bar.is_none());
    }

    #[test]
    fn an_icon_set_with_its_own_points_picks_the_icon_by_them() {
        use book::{CondVo, CondVoKind as K};
        let s = sheet_with(&[(0, 0.0), (1, 40.0), (2, 60.0), (3, 100.0)]);
        // The middle icon from 50, the top icon from 90
        let k = CondKind::Icons("3Arrows".into())
            .with_vos(vec![CondVo::new(K::Num, "0"), CondVo::new(K::Num, "50"), CondVo::new(K::Num, "90")]);
        let p = prep(&s, vec![rule(k, CondLook::default())]);
        let at = |r: u32, x: f64| resolve_cond(&p, Pos::new(r, 0), &Value::Number(x)).icon.unwrap().0;
        assert_eq!(at(0, 0.0), "↓");
        assert_eq!(at(1, 40.0), "↓");
        assert_eq!(at(2, 60.0), "→");
        assert_eq!(at(3, 100.0), "↑");
        // A point with gte="0" needs a greater value
        let mut strict = CondVo::new(K::Num, "60");
        strict.gte = false;
        let k = CondKind::Icons("3Arrows".into()).with_vos(vec![CondVo::new(K::Num, "0"), strict, CondVo::new(K::Num, "90")]);
        let p = prep(&s, vec![rule(k, CondLook::default())]);
        assert_eq!(resolve_cond(&p, Pos::new(2, 0), &Value::Number(60.0)).icon.unwrap().0, "↓");
    }

    #[test]
    fn a_reversed_icon_set_and_the_options_of_a_bar_change_what_is_drawn() {
        let s = sheet_with(&[(0, 0.0), (1, 5.0), (2, 10.0)]);
        let opts = book::CondOpts { reverse: true, hide_value: true, ..Default::default() };
        let look = CondLook { opts, ..Default::default() };
        let p = prep(&s, vec![rule(CondKind::Icons("3Arrows".into()), look)]);
        let low = resolve_cond(&p, Pos::new(0, 0), &Value::Number(0.0));
        let high = resolve_cond(&p, Pos::new(2, 0), &Value::Number(10.0));
        assert_eq!((low.icon.unwrap().0, high.icon.unwrap().0), ("↑", "↓"));
        assert!(low.hide_value);
        // A bar with its own lengths hands them on; the plain one has none
        let opts = book::CondOpts { min_len: Some(0), max_len: Some(100), ..Default::default() };
        let p = prep(&s, vec![rule(CondKind::Bar("638EC6".into()), CondLook { opts, ..Default::default() })]);
        let r = resolve_cond(&p, Pos::new(0, 0), &Value::Number(0.0));
        assert_eq!(bar_share_in(0.0, r.bar_lens), 0.0);
        assert_eq!(bar_share_in(1.0, r.bar_lens), 1.0);
        let p = prep(&s, vec![rule(CondKind::Bar("638EC6".into()), CondLook::default())]);
        let r = resolve_cond(&p, Pos::new(0, 0), &Value::Number(0.0));
        assert!(r.bar_lens.is_none() && !r.hide_value);
    }

    #[test]
    fn icon_sets_have_three_levels() {
        let s = sheet_with(&[(0, 0.0), (1, 5.0), (2, 10.0)]);
        let p = prep(&s, vec![rule(CondKind::Icons("3Arrows".into()), CondLook::default())]);
        assert_eq!(resolve_cond(&p, Pos::new(0, 0), &Value::Number(0.0)).icon.unwrap().0, "↓");
        assert_eq!(resolve_cond(&p, Pos::new(1, 0), &Value::Number(5.0)).icon.unwrap().0, "→");
        assert_eq!(resolve_cond(&p, Pos::new(2, 0), &Value::Number(10.0)).icon.unwrap().0, "↑");
        // 矢印でないセットは信号の丸。**色は3段で違う**
        let p2 = prep(&s, vec![rule(CondKind::Icons("3TrafficLights1".into()), CondLook::default())]);
        let lo = resolve_cond(&p2, Pos::new(0, 0), &Value::Number(0.0)).icon.unwrap();
        let hi = resolve_cond(&p2, Pos::new(2, 0), &Value::Number(10.0)).icon.unwrap();
        assert_eq!((lo.0, hi.0), ("●", "●"));
        assert_ne!(lo.1, hi.1);
    }

    #[test]
    fn outside_the_range_returns_nothing() {
        let s = sheet_with(&[(0, 50.0)]);
        let p = prep(&s, vec![rule(
            CondKind::Cmp(CondOp::Gt, 10.0),
            CondLook { fill: Some("FF0000".into()), ..Default::default() },
        )]);
        // 規則の範囲は A1:A4 — B1 は外
        assert_eq!(resolve_cond(&p, Pos::new(0, 1), &Value::Number(50.0)), CondResolved::default());
    }

    #[test]
    fn a_bar_with_its_own_points_measures_from_them() {
        use book::{CondVo, CondVoKind as K};
        let s = sheet_with(&[(0, 0.0), (1, 50.0), (2, 100.0), (3, 200.0)]);
        // From the number 0 to 50 percent of the way between the lowest and highest value (100)
        let k = CondKind::Bar("638EC6".into()).with_vos(vec![CondVo::new(K::Num, "0"), CondVo::new(K::Percent, "50")]);
        let p = prep(&s, vec![rule(k, CondLook::default())]);
        let t = |r: u32, v: f64| resolve_cond(&p, Pos::new(r, 0), &Value::Number(v)).bar.map(|b| b.0).unwrap();
        assert!((t(0, 0.0) - 0.0).abs() < 1e-9);
        assert!((t(1, 50.0) - 0.5).abs() < 1e-9);
        assert!((t(3, 200.0) - 1.0).abs() < 1e-9, "past the last point the bar is full");
    }
}
