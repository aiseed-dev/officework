//! Euro-Office's conditional formatting windows: the manager (FormatRulesManagerDlg.js: the
//! rules with what they apply to and how they look, New, Edit, Delete and the arrows) and the
//! rule editor (FormatRulesEditDlg.js: the category of the rule, its condition, the format and a
//! preview). The engine has fewer kinds than Euro-Office has rules; the others (text that begins
//! or ends, blanks, errors, time periods, percent, standard deviations) are written as a formula
//! rule that draws the same.

use crate::form::{header, with_caret, Form, FormData};
use crate::*;
use book::{CondKind, CondLook, CondMore, CondOp, CondPeriod, CondRule};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use ui::theme::Chrome;

/// The colours the editor offers for fonts, fills and scales.
const PALETTE: [&str; 14] = [
    "FF0000", "FFC7CE", "FFEB9C", "FFFF00", "C6EFCE", "00B050", "9BC2E6", "0070C0",
    "F4B084", "7030A0", "BFBFBF", "000000", "FFFFFF", "63BE7B",
];
const ICON_SETS: [&str; 6] = ["3Arrows", "3TrafficLights1", "3Signs", "3Symbols", "4Arrows", "5Rating"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cat {
    Value,
    TopBottom,
    Average,
    Text,
    Time,
    Blanks,
    Dup,
    Scale2,
    Scale3,
    Bar,
    Icons,
    Formula,
}

pub(crate) const CATS: [Cat; 12] = [
    Cat::Value, Cat::TopBottom, Cat::Average, Cat::Text, Cat::Time, Cat::Blanks, Cat::Dup,
    Cat::Scale2, Cat::Scale3, Cat::Bar, Cat::Icons, Cat::Formula,
];

impl Cat {
    fn label(self) -> &'static str {
        match self {
            Cat::Value => ui::t!("cfc_value"),
            Cat::TopBottom => ui::t!("cfc_topbottom"),
            Cat::Average => ui::t!("cfc_average"),
            Cat::Text => ui::t!("cfc_text"),
            Cat::Time => ui::t!("cfc_time"),
            Cat::Blanks => ui::t!("cfc_blanks"),
            Cat::Dup => ui::t!("cfc_dup"),
            Cat::Scale2 => ui::t!("cfc_scale2"),
            Cat::Scale3 => ui::t!("cfc_scale3"),
            Cat::Bar => ui::t!("cfc_bar"),
            Cat::Icons => ui::t!("cfc_icons"),
            Cat::Formula => ui::t!("cfc_formula"),
        }
    }

    /// The rules of the category (the second combo box)
    pub(crate) fn rules(self) -> Vec<&'static str> {
        match self {
            Cat::Value => vec![
                ui::t!("cfr_greater"), ui::t!("cfr_greater_eq"), ui::t!("cfr_less"), ui::t!("cfr_less_eq"),
                ui::t!("cfr_equal"), ui::t!("cfr_not_equal"), ui::t!("cfr_between"), ui::t!("cfr_not_between"),
            ],
            Cat::TopBottom => vec![ui::t!("cfr_top"), ui::t!("cfr_bottom")],
            Cat::Average => vec![
                ui::t!("cfr_above"), ui::t!("cfr_below"), ui::t!("cfr_eq_above"), ui::t!("cfr_eq_below"),
                ui::t!("cfr_1above"), ui::t!("cfr_1below"), ui::t!("cfr_2above"), ui::t!("cfr_2below"),
                ui::t!("cfr_3above"), ui::t!("cfr_3below"),
            ],
            Cat::Text => vec![ui::t!("cfr_contains"), ui::t!("cfr_not_contains"), ui::t!("cfr_begins"), ui::t!("cfr_ends")],
            Cat::Time => vec![
                ui::t!("cfr_yesterday"), ui::t!("cfr_today"), ui::t!("cfr_tomorrow"), ui::t!("cfr_last7"),
                ui::t!("cfr_last_week"), ui::t!("cfr_this_week"), ui::t!("cfr_next_week"),
                ui::t!("cfr_last_month"), ui::t!("cfr_this_month"), ui::t!("cfr_next_month"),
            ],
            Cat::Blanks => vec![ui::t!("cfr_blanks"), ui::t!("cfr_not_blanks"), ui::t!("cfr_errors"), ui::t!("cfr_not_errors")],
            Cat::Dup => vec![ui::t!("cfr_duplicate"), ui::t!("cfr_unique")],
            _ => vec![],
        }
    }

    fn has_format(self) -> bool {
        !matches!(self, Cat::Scale2 | Cat::Scale3 | Cat::Bar | Cat::Icons)
    }
}

/// The ids of the entries of Euro-Office's Conditional Formatting menu that open the rule
/// window with a category (row) and a rule (column) chosen.
pub(crate) const CFP: [[&str; 10]; 7] = [
    ["cfp-0-0", "cfp-0-1", "cfp-0-2", "cfp-0-3", "cfp-0-4", "cfp-0-5", "cfp-0-6", "cfp-0-7", "", ""],
    ["cfp-1-0", "cfp-1-1", "cfp-1-2", "cfp-1-3", "", "", "", "", "", ""],
    ["cfp-2-0", "cfp-2-1", "cfp-2-2", "cfp-2-3", "cfp-2-4", "cfp-2-5", "cfp-2-6", "cfp-2-7", "cfp-2-8", "cfp-2-9"],
    ["cfp-3-0", "cfp-3-1", "cfp-3-2", "cfp-3-3", "", "", "", "", "", ""],
    ["cfp-4-0", "cfp-4-1", "cfp-4-2", "cfp-4-3", "cfp-4-4", "cfp-4-5", "cfp-4-6", "cfp-4-7", "cfp-4-8", "cfp-4-9"],
    ["cfp-5-0", "cfp-5-1", "cfp-5-2", "cfp-5-3", "", "", "", "", "", ""],
    ["cfp-6-0", "cfp-6-1", "", "", "", "", "", "", "", ""],
];

/// Works the engine's kind out from what the editor says.
pub(crate) fn build_kind(cat: Cat, rule: usize, r1: &str, r2: &str, percent: bool, range: (Pos, Pos), colours: &[String; 3], icons: usize) -> Result<CondKind, String> {
    let tl = range.0.a1();
    let num = |s: &str| s.trim().replace(',', "").parse::<f64>().ok();
    Ok(match cat {
        Cat::Value => {
            let ops = [CondOp::Gt, CondOp::Ge, CondOp::Lt, CondOp::Le, CondOp::Eq, CondOp::Ne];
            if rule < 6 {
                match num(r1) {
                    Some(v) => CondKind::Cmp(ops[rule], v),
                    None => {
                        if r1.trim().is_empty() {
                            return Err(ui::t!("cf_need_value").to_string());
                        }
                        let sym = [">", ">=", "<", "<=", "=", "<>"][rule];
                        CondKind::Formula(format!("{tl}{sym}{}", r1.trim().trim_start_matches('=')))
                    }
                }
            } else {
                match (num(r1), num(r2)) {
                    (Some(a), Some(b)) => CondKind::Between(a.min(b), a.max(b), rule == 7),
                    _ => return Err(ui::t!("cf_need_value").to_string()),
                }
            }
        }
        Cat::TopBottom => {
            let n = num(r1).filter(|n| *n >= 1.0).ok_or_else(|| ui::t!("cf_need_value").to_string())? as u32;
            if percent {
                CondKind::More(CondMore::TopPercent(n, rule == 1))
            } else {
                CondKind::Top(n, rule == 1)
            }
        }
        Cat::Average => match rule {
            0 => CondKind::Avg(false),
            1 => CondKind::Avg(true),
            2 => CondKind::More(CondMore::AvgEx { below: false, equal: true, std: 0 }),
            3 => CondKind::More(CondMore::AvgEx { below: true, equal: true, std: 0 }),
            4 => CondKind::More(CondMore::AvgEx { below: false, equal: false, std: 1 }),
            5 => CondKind::More(CondMore::AvgEx { below: true, equal: false, std: 1 }),
            6 => CondKind::More(CondMore::AvgEx { below: false, equal: false, std: 2 }),
            7 => CondKind::More(CondMore::AvgEx { below: true, equal: false, std: 2 }),
            8 => CondKind::More(CondMore::AvgEx { below: false, equal: false, std: 3 }),
            _ => CondKind::More(CondMore::AvgEx { below: true, equal: false, std: 3 }),
        },
        Cat::Text => {
            if r1.is_empty() {
                return Err(ui::t!("cf_need_value").to_string());
            }
            match rule {
                0 => CondKind::Text(r1.to_string()),
                1 => CondKind::More(CondMore::NotContains(r1.to_string())),
                2 => CondKind::More(CondMore::Begins(r1.to_string())),
                _ => CondKind::More(CondMore::Ends(r1.to_string())),
            }
        }
        Cat::Time => CondKind::More(CondMore::Period(CondPeriod::ALL[rule.min(CondPeriod::ALL.len() - 1)])),
        Cat::Blanks => CondKind::More(match rule {
            0 => CondMore::Blanks(true),
            1 => CondMore::Blanks(false),
            2 => CondMore::Errors(true),
            _ => CondMore::Errors(false),
        }),
        Cat::Dup => CondKind::Dup(rule == 1),
        Cat::Scale2 => CondKind::Scale(colours[0].clone(), None, colours[2].clone()),
        Cat::Scale3 => CondKind::Scale(colours[0].clone(), Some(colours[1].clone()), colours[2].clone()),
        Cat::Bar => CondKind::Bar(colours[0].clone()),
        Cat::Icons => CondKind::Icons(ICON_SETS[icons.min(ICON_SETS.len() - 1)].to_string()),
        Cat::Formula => {
            let f = r1.trim().trim_start_matches('=');
            if f.is_empty() {
                return Err(ui::t!("cf_need_value").to_string());
            }
            CondKind::Formula(f.to_string())
        }
    })
}

/// The reverse: which category, rule and texts show a kind.
pub(crate) fn read_kind(k: &CondKind) -> (Cat, usize, String, String, Option<usize>, [String; 3]) {
    let mut cols = ["F8696B".to_string(), "FFEB84".to_string(), "63BE7B".to_string()];
    let f = |n: f64| format!("{n}");
    match k {
        CondKind::Cmp(op, v) => {
            let i = match op { CondOp::Gt => 0, CondOp::Ge => 1, CondOp::Lt => 2, CondOp::Le => 3, CondOp::Eq => 4, CondOp::Ne => 5 };
            (Cat::Value, i, f(*v), String::new(), None, cols)
        }
        CondKind::Between(a, b, out) => (Cat::Value, if *out { 7 } else { 6 }, f(*a), f(*b), None, cols),
        CondKind::Text(t) => (Cat::Text, 0, t.clone(), String::new(), None, cols),
        CondKind::Dup(u) => (Cat::Dup, *u as usize, String::new(), String::new(), None, cols),
        CondKind::Top(n, b) => (Cat::TopBottom, *b as usize, n.to_string(), String::new(), None, cols),
        CondKind::Avg(b) => (Cat::Average, *b as usize, String::new(), String::new(), None, cols),
        CondKind::Bar(c) => {
            cols[0] = c.clone();
            (Cat::Bar, 0, String::new(), String::new(), None, cols)
        }
        CondKind::Scale(a, m, b) => {
            cols[0] = a.clone();
            cols[2] = b.clone();
            if let Some(m) = m {
                cols[1] = m.clone();
            }
            (if m.is_some() { Cat::Scale3 } else { Cat::Scale2 }, 0, String::new(), String::new(), None, cols)
        }
        CondKind::Icons(n) => (Cat::Icons, 0, String::new(), String::new(), ICON_SETS.iter().position(|s| s == n), cols),
        CondKind::Formula(s) => (Cat::Formula, 0, format!("={s}"), String::new(), None, cols),
        CondKind::More(m) => {
            let none = String::new;
            match m {
                CondMore::TopPercent(n, b) => (Cat::TopBottom, *b as usize, n.to_string(), none(), None, cols),
                CondMore::AvgEx { below, equal, std } => {
                    let i = match (*std, *equal, *below) {
                        (0, _, false) => 2,
                        (0, _, true) => 3,
                        (1, _, false) => 4,
                        (1, _, true) => 5,
                        (2, _, false) => 6,
                        (2, _, true) => 7,
                        (_, _, false) => 8,
                        (_, _, true) => 9,
                    };
                    (Cat::Average, i, none(), none(), None, cols)
                }
                CondMore::NotContains(t) => (Cat::Text, 1, t.clone(), none(), None, cols),
                CondMore::Begins(t) => (Cat::Text, 2, t.clone(), none(), None, cols),
                CondMore::Ends(t) => (Cat::Text, 3, t.clone(), none(), None, cols),
                CondMore::Period(p) => (Cat::Time, CondPeriod::ALL.iter().position(|x| x == p).unwrap_or(0), none(), none(), None, cols),
                CondMore::Blanks(y) => (Cat::Blanks, if *y { 0 } else { 1 }, none(), none(), None, cols),
                CondMore::Errors(y) => (Cat::Blanks, if *y { 2 } else { 3 }, none(), none(), None, cols),
            }
        }
    }
}

// ---- the editor ----

const E_CAT: usize = 0;
const E_RULE: usize = 1;
const E_R1: usize = 2;
const E_R2: usize = 3;
const E_PCT: usize = 4;
const E_BOLD: usize = 5;
const E_ITALIC: usize = 6;
const E_UNDER: usize = 7;
const E_STRIKE: usize = 8;
const E_FONT: usize = 9;
const E_FILL: usize = 10;
const E_C1: usize = 11;
const E_C2: usize = 12;
const E_C3: usize = 13;

pub(crate) struct CfEdit {
    /// The rule that is edited (None for a new one)
    pub(crate) idx: Option<usize>,
    pub(crate) range: (Pos, Pos),
    pub(crate) cat: usize,
    pub(crate) rule: usize,
    pub(crate) percent: bool,
    pub(crate) look: CondLook,
    pub(crate) colours: [String; 3],
    pub(crate) icons: usize,
    /// Which list is open: 0 none, 1 category, 2 rule, 3 items/percent, 4 font colour, 5 fill
    /// colour, 6..=8 scale colours, 9 icon set
    pub(crate) menu: u8,
    /// What was said about a value that does not do
    pub(crate) warn: Option<String>,
    /// The manager this window came from, which gets the rule back
    pub(crate) parent: Option<Box<(CfManager, Vec<Editor>)>>,
}

impl CfEdit {
    fn cat(&self) -> Cat {
        CATS[self.cat]
    }

    pub(crate) fn editor_of(&self, slot: usize) -> usize {
        match slot {
            E_R1 => 0,
            E_R2 => 1,
            _ => 2,
        }
    }

    fn slots(&self) -> Vec<usize> {
        let c = self.cat();
        let mut v = vec![E_CAT];
        if !c.rules().is_empty() { v.push(E_RULE) }
        if matches!(c, Cat::Value | Cat::TopBottom | Cat::Text | Cat::Formula) { v.push(E_R1) }
        if c == Cat::Value && self.rule >= 6 { v.push(E_R2) }
        if c == Cat::TopBottom { v.push(E_PCT) }
        if c.has_format() {
            v.extend([E_BOLD, E_ITALIC, E_UNDER, E_STRIKE, E_FONT, E_FILL]);
        } else if matches!(c, Cat::Scale2 | Cat::Scale3) {
            v.extend([E_C1, E_C3]);
        } else if c == Cat::Bar {
            v.push(E_C1);
        }
        v
    }

    pub(crate) fn next_slot(&self, now: usize, back: bool) -> usize {
        let s = self.slots();
        let i = s.iter().position(|x| *x == now).unwrap_or(0);
        s[if back { (i + s.len() - 1) % s.len() } else { (i + 1) % s.len() }]
    }

    pub(crate) fn step(&mut self, slot: usize, down: bool) {
        let nudge = |v: usize, n: usize| if down { (v + 1).min(n.saturating_sub(1)) } else { v.saturating_sub(1) };
        match slot {
            E_CAT => {
                self.cat = nudge(self.cat, CATS.len());
                self.rule = 0;
            }
            E_RULE => self.rule = nudge(self.rule, self.cat().rules().len()),
            E_PCT => self.percent = down,
            _ => {}
        }
    }
}

impl Calc {
    /// Opens the rule editor for a new rule on the selection or for rule `idx`.
    pub(crate) fn open_cf_edit(&mut self, idx: Option<usize>, parent: Option<Box<(CfManager, Vec<Editor>)>>) {
        let rule = match &parent {
            Some(p) => idx.and_then(|i| p.0.rules.get(i).cloned()),
            None => idx.and_then(|i| self.book.sheets[self.active].cond.get(i).cloned()),
        };
        let range = rule.as_ref().map(|r| r.range).unwrap_or_else(|| self.sel_rect());
        let (cat, rl, r1, r2, icons, cols) = match &rule {
            Some(r) => read_kind(&r.kind),
            None => (Cat::Value, 0, String::new(), String::new(), None, ["F8696B".into(), "FFEB84".into(), "63BE7B".into()]),
        };
        let look = rule.as_ref().map(|r| r.look.clone()).unwrap_or(CondLook {
            color: Some("9C0006".into()), fill: Some("FFC7CE".into()), ..Default::default()
        });
        self.form = Some(Form {
            eds: vec![Editor::new(&r1), Editor::new(&r2), Editor::new("")],
            focus: E_CAT,
            data: FormData::CfEdit(CfEdit {
                idx, range,
                cat: CATS.iter().position(|c| *c == cat).unwrap_or(0),
                rule: rl,
                // A "top percent" rule is edited with its percent box on
                percent: matches!(rule.as_ref().map(|r| &r.kind), Some(CondKind::More(CondMore::TopPercent(..)))),
                look, colours: cols, icons: icons.unwrap_or(0),
                menu: 0, warn: None, parent,
            }),
        });
    }

    /// Opens the editor for a new rule with the category and rule already chosen, as the
    /// entries of Euro-Office's Conditional Formatting menu do.
    pub(crate) fn open_cf_edit_preset(&mut self, cat: Cat, rule: usize, percent: bool) {
        self.open_cf_edit(None, None);
        if let Some(Form { data: FormData::CfEdit(d), eds, .. }) = self.form.as_mut() {
            d.cat = CATS.iter().position(|c| *c == cat).unwrap_or(0);
            d.rule = rule;
            d.percent = percent;
            if cat == Cat::TopBottom {
                eds[0] = Editor::new("10");
            }
        }
    }

    /// OK of the editor: puts the rule on the sheet, or back into the manager's list.
    pub(crate) fn cf_edit_ok(&mut self, mut d: CfEdit, eds: Vec<Editor>) {
        let kind = match build_kind(d.cat(), d.rule, eds[0].text(), eds[1].text(), d.percent, d.range, &d.colours, d.icons) {
            Ok(k) => k,
            Err(w) => {
                d.warn = Some(w);
                self.form = Some(Form { eds, focus: E_R1, data: FormData::CfEdit(d) });
                return;
            }
        };
        let look = if d.cat().has_format() { d.look.clone() } else { CondLook::default() };
        let new = CondRule { range: d.range, kind, look };
        match d.parent.take() {
            Some(p) => {
                let (mut m, meds) = *p;
                match d.idx {
                    Some(i) if i < m.rules.len() => m.rules[i] = new,
                    _ => {
                        m.rules.push(new);
                        m.sel = m.rules.len() - 1;
                    }
                }
                self.form = Some(Form { eds: meds, focus: 0, data: FormData::CfManager(m) });
            }
            None => {
                self.commit();
                self.checkpoint();
                let rules = &mut self.book.sheets[self.active].cond;
                match d.idx {
                    Some(i) if i < rules.len() => rules[i] = new,
                    _ => rules.push(new),
                }
                self.dirty = true;
                self.status = ui::t!("cf_rule_set").into();
            }
        }
    }

    /// Cancel of the editor: the manager comes back as it was.
    pub(crate) fn cf_edit_cancel(&mut self, d: CfEdit) {
        if let Some(p) = d.parent {
            let (m, eds) = *p;
            self.form = Some(Form { eds, focus: 0, data: FormData::CfManager(m) });
        }
    }

    pub(crate) fn cf_edit_view(&self, d: &CfEdit, f: &Form, ch: &Chrome, us: f32, cx: &mut Context<Self>) -> AnyElement {
        let ch = *ch;
        let focus = f.focus;
        let cat = d.cat();
        let sw = |hex: Option<&str>| -> gpui::Div {
            let b = div().w(px(us * 14.0)).h(px(us * 14.0)).rounded(px(2.0)).border_1().border_color(ch.control_border);
            match hex { Some(h) => b.bg(hexc(h)), None => b }
        };
        let combo_of = |id: &'static str, text: SharedString, slot: usize, which: u8, w: f32, cx: &mut Context<Self>| {
            div().w(px(us * w)).flex_none().child(ui::controls::combo(id, text, focus == slot, true, &ch, us, cx,
                move |this, _| {
                    if let Some(Form { data: FormData::CfEdit(d), focus, .. }) = this.form.as_mut() {
                        *focus = slot;
                        d.menu = if d.menu == which { 0 } else { which };
                    }
                }))
        };
        let colour_combo = |id: &'static str, hex: Option<&str>, slot: usize, which: u8, cx: &mut Context<Self>| {
            let label: SharedString = hex.map(|h| format!("#{h}")).unwrap_or_else(|| ui::t!("none").to_string()).into();
            div().id(SharedString::from(format!("{id}-w"))).flex().flex_row().items_center().gap(px(us * 6.0))
                .child(sw(hex)).child(combo_of(id, label, slot, which, 110.0, cx))
        };
        let toggle = |id: &'static str, glyph: &'static str, slot: usize, on: bool, cx: &mut Context<Self>| {
            div().id(id).w(px(us * 28.0)).h(px(us * 22.0)).flex().items_center().justify_center().rounded(px(3.0)).cursor_pointer()
                .border_1().border_color(if focus == slot { ch.input_focus } else { ch.control_border })
                .text_size(px(us * 12.0)).font_weight(gpui::FontWeight::BOLD)
                .bg(if on { ch.hover } else { ch.toolbar }).text_color(ch.text)
                .child(glyph)
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(Form { data: FormData::CfEdit(d), focus, .. }) = this.form.as_mut() {
                        *focus = slot;
                        d.menu = 0;
                        match slot {
                            E_BOLD => d.look.bold = Some(!d.look.bold.unwrap_or(false)),
                            E_ITALIC => d.look.italic = Some(!d.look.italic.unwrap_or(false)),
                            E_UNDER => d.look.underline = Some(!d.look.underline.unwrap_or(false)),
                            _ => d.look.strike = Some(!d.look.strike.unwrap_or(false)),
                        }
                    }
                    cx.notify();
                }))
        };
        let field = |id: &'static str, slot: usize, ed: usize, w: f32, cx: &mut Context<Self>| {
            div().id(id).w(px(us * w)).flex_none()
                .child(ui::controls::field(with_caret(&f.eds[ed], focus == slot), focus == slot, true, &ch, us))
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(Form { data: FormData::CfEdit(d), focus, .. }) = this.form.as_mut() {
                        *focus = slot;
                        d.menu = 0;
                    }
                    cx.notify();
                }))
        };
        let rules = cat.rules();
        let rule_label: SharedString = rules.get(d.rule).copied().unwrap_or("").into();
        let mut body = div().p(px(us * 16.0)).min_h(px(us * 250.0)).flex().flex_col().gap(px(us * 8.0))
            .child(header(&ch, us, ui::t!("cf_rule")))
            .child(combo_of("cfe-cat", cat.label().into(), E_CAT, 1, 300.0, cx));
        // The condition
        let mut cond = div().flex().flex_row().gap(px(us * 10.0)).items_center();
        if !rules.is_empty() {
            cond = cond.child(combo_of("cfe-rule", rule_label, E_RULE, 2, 200.0, cx));
        }
        match cat {
            Cat::Value => {
                cond = cond.child(field("cfe-r1", E_R1, 0, 90.0, cx));
                if d.rule >= 6 {
                    cond = cond.child(field("cfe-r2", E_R2, 1, 90.0, cx));
                }
            }
            Cat::TopBottom => {
                cond = cond.child(field("cfe-r1", E_R1, 0, 60.0, cx))
                    .child(combo_of("cfe-pct", if d.percent { ui::t!("fc_percent") } else { ui::t!("fc_items") }.into(), E_PCT, 3, 90.0, cx));
            }
            Cat::Text => cond = cond.child(field("cfe-r1", E_R1, 0, 170.0, cx)),
            Cat::Formula => cond = cond.child(field("cfe-r1", E_R1, 0, 380.0, cx)),
            _ => {}
        }
        body = body.child(cond);
        if cat.has_format() {
            let l = &d.look;
            body = body.child(header(&ch, us, ui::t!("cf_format")))
                .child(div().flex().flex_row().gap(px(us * 6.0)).items_center()
                    .child(toggle("cfe-b", "B", E_BOLD, l.bold == Some(true), cx))
                    .child(toggle("cfe-i", "I", E_ITALIC, l.italic == Some(true), cx))
                    .child(toggle("cfe-u", "U", E_UNDER, l.underline == Some(true), cx))
                    .child(toggle("cfe-s", "S", E_STRIKE, l.strike == Some(true), cx))
                    .child(div().w(px(us * 10.0)))
                    .child(div().text_size(px(us * 11.0)).child(ui::t!("cf_font_color")))
                    .child(colour_combo("cfe-font", l.color.as_deref(), E_FONT, 4, cx))
                    .child(div().text_size(px(us * 11.0)).child(ui::t!("cf_fill_color")))
                    .child(colour_combo("cfe-fill", l.fill.as_deref(), E_FILL, 5, cx)))
                .child(header(&ch, us, ui::t!("cf_preview")))
                .child({
                    let mut p = div().h(px(us * 40.0)).w_full().flex().items_center().justify_center()
                        .border_1().border_color(ch.control_border).rounded(px(2.0)).text_size(px(us * 14.0))
                        .text_color(l.color.as_deref().map(hexc).unwrap_or(ch.text))
                        .bg(l.fill.as_deref().map(hexc).unwrap_or(ch.toolbar));
                    if l.bold == Some(true) { p = p.font_weight(gpui::FontWeight::BOLD) }
                    if l.italic == Some(true) { p = p.italic() }
                    if l.underline == Some(true) { p = p.underline() }
                    if l.strike == Some(true) { p = p.line_through() }
                    p.child("AaBbCcYyZz")
                });
        } else if matches!(cat, Cat::Scale2 | Cat::Scale3) {
            let mut row = div().flex().flex_row().gap(px(us * 10.0))
                .child(colour_combo("cfe-c1", Some(&d.colours[0]), E_C1, 6, cx));
            if cat == Cat::Scale3 {
                row = row.child(colour_combo("cfe-c2", Some(&d.colours[1]), E_C2, 7, cx));
            }
            row = row.child(colour_combo("cfe-c3", Some(&d.colours[2]), E_C3, 8, cx));
            body = body.child(row);
            // A strip that shows the scale
            let strip = div().h(px(us * 20.0)).w_full().flex().flex_row().rounded(px(2.0)).overflow_hidden()
                .children((0..24).map(|i| {
                    let t = i as f32 / 23.0;
                    div().flex_1().h_full().bg(scale_colour(&d.colours, cat == Cat::Scale3, t))
                }));
            body = body.child(header(&ch, us, ui::t!("cf_preview"))).child(strip);
        } else if cat == Cat::Bar {
            body = body.child(colour_combo("cfe-c1", Some(&d.colours[0]), E_C1, 6, cx));
        } else if cat == Cat::Icons {
            body = body.child(combo_of("cfe-icons", ICON_SETS[d.icons.min(5)].into(), E_C1, 9, 200.0, cx));
        }
        if let Some(w) = &d.warn {
            body = body.child(div().text_size(px(us * 11.0)).text_color(ch.primary).child(SharedString::from(w.clone())));
        }

        let look = ui::picklist::Look {
            bg: ch.toolbar, border: ch.border, fg: ch.text, dim: ch.text2, ghost: ch.text3,
            hover: ch.hover, accent: ch.accent, scale: us,
        };
        let overlay: Option<AnyElement> = (d.menu != 0).then(|| {
            let kind = d.menu;
            let (items, sel, x, at, w): (Vec<(String, String)>, usize, f32, f32, f32) = match kind {
                1 => (CATS.iter().enumerate().map(|(i, c)| (i.to_string(), c.label().to_string())).collect(), d.cat, 17.0, 36.0 + 16.0 + 16.0 + 22.0, 300.0),
                2 => (rules.iter().enumerate().map(|(i, r)| (i.to_string(), r.to_string())).collect(), d.rule, 17.0, 36.0 + 16.0 + 16.0 + 22.0 + 8.0 + 22.0, 200.0),
                3 => (vec![("0".into(), ui::t!("fc_items").to_string()), ("1".into(), ui::t!("fc_percent").to_string())], d.percent as usize, 17.0 + 210.0 + 70.0, 36.0 + 16.0 + 16.0 + 22.0 + 8.0 + 22.0, 90.0),
                9 => (ICON_SETS.iter().enumerate().map(|(i, s)| (i.to_string(), s.to_string())).collect(), d.icons, 17.0, 36.0 + 16.0 + 16.0 + 22.0 + 8.0 + 22.0 + 8.0 + 22.0, 200.0),
                _ => (
                    std::iter::once(("n".to_string(), ui::t!("none").to_string()))
                        .chain(PALETTE.iter().map(|c| (c.to_string(), format!("#{c}")))).collect(),
                    usize::MAX, 17.0 + if kind == 4 { 300.0 } else { 17.0 + 220.0 }, 36.0 + 16.0 + 16.0 + 22.0 + 8.0 + 22.0 + 8.0 + 16.0 + 22.0, 120.0,
                ),
            };
            ui::picklist::panel(&look,
                Some(&ui::picklist::Place { x: us * x, at: us * at, up: false, max_h: 250.0 * us,
                    width: ui::picklist::Width::Fixed(us * w), grid: None }),
                None, None, &items, sel,
                |k| if k.len() == 6 && k.chars().all(|c| c.is_ascii_hexdigit()) {
                    ui::picklist::Deco { swatch: Some(Some(k.to_string())), font: None }
                } else if k == "n" {
                    ui::picklist::Deco { swatch: Some(None), font: None }
                } else {
                    ui::picklist::Deco::default()
                }, cx,
                move |this: &mut Calc, key, _| {
                    if let Some(Form { data: FormData::CfEdit(d), .. }) = this.form.as_mut() {
                        let hex = (key != "n" && key.len() == 6).then(|| key.to_string());
                        match kind {
                            1 => {
                                d.cat = key.parse().unwrap_or(0);
                                d.rule = 0;
                            }
                            2 => d.rule = key.parse().unwrap_or(0),
                            3 => d.percent = key == "1",
                            4 => d.look.color = hex,
                            5 => d.look.fill = hex,
                            6 => if let Some(h) = hex { d.colours[0] = h },
                            7 => if let Some(h) = hex { d.colours[1] = h },
                            8 => if let Some(h) = hex { d.colours[2] = h },
                            _ => d.icons = key.parse().unwrap_or(0),
                        }
                        d.menu = 0;
                    }
                }).into_any_element()
        });
        crate::form::dialog(&ch, us, 491.0, if d.idx.is_some() { ui::t!("cf_title_edit") } else { ui::t!("cf_title_new") }, cx, body, overlay)
    }
}

fn hexc(h: &str) -> gpui::Rgba {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
    gpui::rgb(v)
}

fn scale_colour(c: &[String; 3], three: bool, t: f32) -> gpui::Rgba {
    let (a, m, b) = (hexc(&c[0]), hexc(&c[1]), hexc(&c[2]));
    let mix = |x: gpui::Rgba, y: gpui::Rgba, t: f32| gpui::Rgba {
        r: x.r + (y.r - x.r) * t, g: x.g + (y.g - x.g) * t, b: x.b + (y.b - x.b) * t, a: 1.0,
    };
    if three {
        if t < 0.5 { mix(a, m, t * 2.0) } else { mix(m, b, (t - 0.5) * 2.0) }
    } else {
        mix(a, b, t)
    }
}

// ---- the manager ----

pub(crate) struct CfManager {
    /// A copy of the sheet's rules; OK puts it back
    pub(crate) rules: Vec<CondRule>,
    pub(crate) sel: usize,
    pub(crate) top: usize,
    /// Show the rules of the selection only (false: of the whole sheet)
    pub(crate) selection_only: bool,
    pub(crate) selection: (Pos, Pos),
    pub(crate) menu: u8,
}

const M_ROWS: usize = 7;

impl CfManager {
    pub(crate) fn step(&mut self, down: bool) {
        let shown = self.shown();
        let Some(at) = shown.iter().position(|i| *i == self.sel) else {
            if let Some(f) = shown.first() { self.sel = *f }
            return;
        };
        let to = if down { (at + 1).min(shown.len() - 1) } else { at.saturating_sub(1) };
        self.sel = shown[to];
        if to < self.top { self.top = to } else if to >= self.top + M_ROWS { self.top = to + 1 - M_ROWS }
    }

    /// Indexes of the rules the list shows.
    fn shown(&self) -> Vec<usize> {
        let (a, b) = self.selection;
        (0..self.rules.len())
            .filter(|i| {
                !self.selection_only || {
                    let (c, d) = self.rules[*i].range;
                    c.row <= b.row && a.row <= d.row && c.col <= b.col && a.col <= d.col
                }
            })
            .collect()
    }
}

impl Calc {
    pub(crate) fn open_cf_manager(&mut self) {
        self.commit();
        let sel = self.sel_rect();
        let rules = self.book.sheets[self.active].cond.clone();
        let mut m = CfManager { rules, sel: 0, top: 0, selection_only: false, selection: sel, menu: 0 };
        if let Some(f) = m.shown().first() {
            m.sel = *f;
        }
        self.close_menus();
        self.form = Some(Form { eds: vec![Editor::new("")], focus: 0, data: FormData::CfManager(m) });
    }

    pub(crate) fn cf_manager_ok(&mut self, m: CfManager) {
        self.checkpoint();
        self.book.sheets[self.active].cond = m.rules;
        self.dirty = true;
        recalc_book(&mut self.book, self.active);
        self.status = ui::t!("cf_rules_saved").into();
    }

    /// New, Edit, Delete, Up and Down of the manager.
    pub(crate) fn cf_manager_act(&mut self, act: u8) {
        let Some(Form { data: FormData::CfManager(m), .. }) = self.form.as_mut() else { return };
        match act {
            0 | 1 => {
                // New (0) and Edit (1) open the editor over the manager
                if act == 1 && m.sel >= m.rules.len() {
                    return;
                }
                let idx = if act == 1 { Some(m.sel) } else { None };
                let Some(Form { eds, data: FormData::CfManager(m), .. }) = self.form.take() else { return };
                self.open_cf_edit(idx, Some(Box::new((m, eds))));
            }
            2 => {
                if m.sel < m.rules.len() {
                    m.rules.remove(m.sel);
                    m.sel = m.sel.min(m.rules.len().saturating_sub(1));
                }
            }
            3 => {
                if m.sel > 0 && m.sel < m.rules.len() {
                    m.rules.swap(m.sel, m.sel - 1);
                    m.sel -= 1;
                }
            }
            _ => {
                if m.sel + 1 < m.rules.len() {
                    m.rules.swap(m.sel, m.sel + 1);
                    m.sel += 1;
                }
            }
        }
    }

    pub(crate) fn cf_manager_view(&self, m: &CfManager, _f: &Form, ch: &Chrome, us: f32, cx: &mut Context<Self>) -> AnyElement {
        let ch = *ch;
        let scope: SharedString = if m.selection_only { ui::t!("cf_selection") } else { ui::t!("cf_sheet") }.into();
        let btn = |id: &'static str, label: &'static str, act: u8, cx: &mut Context<Self>| {
            crate::dlg::plain(&ch, us, id, label).min_w(px(us * 28.0)).px(px(us * 10.0))
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.cf_manager_act(act);
                    cx.notify();
                }))
        };
        let shown = m.shown();
        let mut list = div().id("cfm-list").w_full().h(px(us * (30.0 * M_ROWS as f32 + 28.0))).flex().flex_col().overflow_hidden()
            .border_1().border_color(ch.control_border).rounded(px(4.0)).bg(ch.toolbar)
            .child(div().h(px(us * 28.0)).flex_none().flex().flex_row().items_center().px(px(us * 8.0))
                .border_b_1().border_color(ch.divider).text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD)
                .child(div().w(px(us * 220.0)).child(ui::t!("cf_rules")))
                .child(div().w(px(us * 130.0)).child(ui::t!("cf_apply")))
                .child(div().flex_1().child(ui::t!("cf_format"))));
        for (n, i) in shown.iter().enumerate().skip(m.top).take(M_ROWS) {
            let i = *i;
            let r = &m.rules[i];
            let on = i == m.sel;
            let mut prev = div().w(px(us * 110.0)).h(px(us * 20.0)).flex().items_center().justify_center()
                .border_1().border_color(ch.control_border).text_size(px(us * 11.0))
                .bg(r.look.fill.as_deref().map(hexc).unwrap_or(ch.toolbar))
                .text_color(r.look.color.as_deref().map(hexc).unwrap_or(ch.text));
            if r.look.bold == Some(true) { prev = prev.font_weight(gpui::FontWeight::BOLD) }
            if r.look.italic == Some(true) { prev = prev.italic() }
            let _ = n;
            list = list.child(
                div().id(SharedString::from(format!("cfm-r{i}"))).h(px(us * 30.0)).flex_none().flex().flex_row().items_center().px(px(us * 8.0))
                    .text_size(px(us * 11.0)).cursor_pointer()
                    .when(on, |d| d.bg(ch.primary).text_color(gpui::white()))
                    .child(div().w(px(us * 220.0)).whitespace_nowrap().overflow_hidden().child(SharedString::from(cond_kind_name(&r.kind))))
                    .child(div().w(px(us * 130.0)).child(SharedString::from(format!("{}:{}", r.range.0.a1(), r.range.1.a1()))))
                    .child(prev.child("AaBbCcYyZz"))
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(Form { data: FormData::CfManager(m), .. }) = this.form.as_mut() {
                            m.sel = i;
                            m.menu = 0;
                        }
                        if e.click_count >= 2 {
                            this.cf_manager_act(1);
                        }
                        cx.notify();
                    })),
            );
        }
        let body = div().p(px(us * 16.0)).flex().flex_col().gap(px(us * 8.0))
            .child(div().text_size(px(us * 11.0)).child(ui::t!("cf_scope")))
            .child(div().flex().flex_row().gap(px(us * 6.0)).items_center()
                .child(div().w(px(us * 185.0)).child(ui::controls::combo("cfm-scope", scope, false, true, &ch, us, cx, |this, _| {
                    if let Some(Form { data: FormData::CfManager(m), .. }) = this.form.as_mut() {
                        m.selection_only = !m.selection_only;
                        if let Some(f) = m.shown().first() { m.sel = *f; m.top = 0 }
                    }
                })))
                .child(div().flex_1())
                .child(btn("cfm-new", ui::t!("cf_new"), 0, cx))
                .child(btn("cfm-edit", ui::t!("cf_edit"), 1, cx))
                .child(btn("cfm-up", "▲", 3, cx))
                .child(btn("cfm-down", "▼", 4, cx))
                .child(btn("cfm-del", ui::t!("cf_delete"), 2, cx)))
            .child(list);
        crate::form::dialog(&ch, us, 560.0, ui::t!("cf_title"), cx, body, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range() -> (Pos, Pos) {
        (Pos::new(1, 1), Pos::new(9, 1))
    }

    fn cols() -> [String; 3] {
        ["F8696B".into(), "FFEB84".into(), "63BE7B".into()]
    }

    #[test]
    fn native_kinds_go_both_ways() {
        let k = build_kind(Cat::Value, 1, "100", "", false, range(), &cols(), 0).unwrap();
        assert_eq!(k, CondKind::Cmp(CondOp::Ge, 100.0));
        let (c, r, a, _, _, _) = read_kind(&k);
        assert_eq!((c, r, a.as_str()), (Cat::Value, 1, "100"));
        let k = build_kind(Cat::Value, 7, "5", "1", false, range(), &cols(), 0).unwrap();
        assert_eq!(k, CondKind::Between(1.0, 5.0, true));
        assert_eq!(build_kind(Cat::TopBottom, 1, "3", "", false, range(), &cols(), 0).unwrap(), CondKind::Top(3, true));
        assert_eq!(build_kind(Cat::Dup, 1, "", "", false, range(), &cols(), 0).unwrap(), CondKind::Dup(true));
        assert_eq!(build_kind(Cat::Scale2, 0, "", "", false, range(), &cols(), 0).unwrap(), CondKind::Scale("F8696B".into(), None, "63BE7B".into()));
    }

    #[test]
    fn the_rules_have_types_of_their_own() {
        let k = |cat, rule, r1: &str, pct| build_kind(cat, rule, r1, "", pct, range(), &cols(), 0).unwrap();
        assert_eq!(k(Cat::Text, 2, "ab", false), CondKind::More(CondMore::Begins("ab".into())));
        assert_eq!(k(Cat::Blanks, 2, "", false), CondKind::More(CondMore::Errors(true)));
        assert_eq!(k(Cat::Average, 4, "", false), CondKind::More(CondMore::AvgEx { below: false, equal: false, std: 1 }));
        assert_eq!(k(Cat::TopBottom, 1, "20", true), CondKind::More(CondMore::TopPercent(20, true)));
        assert_eq!(k(Cat::Time, 1, "", false), CondKind::More(CondMore::Period(CondPeriod::Today)));
        // And back to the editor
        for (cat, rule, r1, pct) in [(Cat::Text, 3, "x", false), (Cat::Average, 7, "", false), (Cat::Time, 9, "", false), (Cat::Blanks, 1, "", false)] {
            let (c, r, a, _, _, _) = read_kind(&k(cat, rule, r1, pct));
            assert_eq!((c, r, a.as_str()), (cat, rule, r1));
        }
        assert_eq!(k(Cat::Value, 4, "=\"x\"", false), CondKind::Formula("B2=\"x\"".into()));
        assert!(build_kind(Cat::Value, 0, "", "", false, range(), &cols(), 0).is_err());
    }
}
