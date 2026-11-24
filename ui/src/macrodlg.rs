//! The macros dialog, **shared by calc and writer** (stage 2 of
//! docs/sekkei/python-macro.ja.adoc).
//!
//! The look is Euro-Office's `Common.Views.MacrosDialog`
//! (vendor/web-apps/apps/common/main/lib/view/MacrosDialog.js and
//! resources/less/macros-dialog.less): a 810 x 512 window that can be
//! resized (minimum 750 x 350); on the left a list of macros and, in calc
//! only, a list of custom functions, each with a header and add buttons; on
//! the right a row of buttons (undo, redo, run, debug, copy, rename, delete)
//! over the code; Save and Cancel at the bottom.
//!
//! What differs from Euro-Office is stated here once:
//!
//! * no "autostart" check box (SEKKEI: opening never runs a macro)
//! * the output pane under the code (Debug and a failed Run fill it)
//! * the macros are files of the document's folder, so Save writes them
//!
//! This file keeps the model and draws it. What needs the application (run a
//! macro, ask the AI, close) comes back as an [`Eff`] and the application
//! does it. Add, rename, copy and delete only change the model; **Save**
//! writes `.py` files and `pyproject.toml` (through `pyrun::entry`), and
//! **Cancel** throws the changes away.

use crate::pyedit::{colorize, tok_color, PyEdit};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, Rgba, SharedString};
use kumihan::Editor;
use pyrun::entry::{self, Entry};
use std::path::PathBuf;

/// The two lists of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Macro,
    Func,
}

/// Where the keys go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Code,
    /// The name box of the rename window
    Rename,
    /// The text box of the "create from description" window
    Ai,
}

/// One macro or custom function of the dialog.
pub struct Item {
    pub kind: Kind,
    pub group: &'static str,
    pub name: String,
    /// The entry on disk; `None` for one made in this dialog and not saved yet
    pub orig: Option<Entry>,
    pub edit: PyEdit,
    /// True for an entry of an installed package (it is not in the binder)
    pub readonly: bool,
}

impl Item {
    pub fn dirty(&self) -> bool {
        self.orig.is_none() || self.edit.dirty() || self.orig.as_ref().is_some_and(|o| o.name != self.name)
    }
}

/// What a run left behind (the pane under the code).
#[derive(Clone, Debug, Default)]
pub struct Output {
    pub text: String,
    /// Line (0-based) of the macro's own file where the error is
    pub err_line: Option<usize>,
    pub failed: bool,
}

/// What a press or a key asks of the dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Select(usize),
    Add(Kind),
    AiMenu,
    AiOpen,
    AiOk,
    AiCancel,
    Undo,
    Redo,
    Run,
    Debug,
    Copy,
    Rename,
    RenameOk,
    RenameCancel,
    Delete,
    Save,
    Cancel,
    /// A press on the grip at the bottom right corner
    Resize(f32, f32),
    /// The mouse moved while the grip is held
    Drag(f32, f32),
    DragEnd,
    Noop,
}

/// What the application has to do after [`MacroDialog::act`].
#[derive(Clone, Debug, PartialEq)]
pub enum Eff {
    /// Close the dialog
    Close,
    /// Run this entry (already saved). `debug` fills the output pane
    Run { entry: Box<EntryRef>, debug: bool },
    /// Ask the AI to write a macro from this description
    Ai(String),
    /// A message for the status bar
    Status(String),
    /// The files were written; the lists of the application are to be read again
    Saved,
}

/// `Entry` without the derive noise (it is `Debug + PartialEq` already).
pub type EntryRef = Entry;

pub struct MacroDialog {
    /// calc: custom functions are shown, and a macro is `def main()`
    pub calc: bool,
    pub binder: Option<PathBuf>,
    pub items: Vec<Item>,
    pub sel: Option<usize>,
    removed: Vec<Entry>,
    /// A broken `pyproject.toml`: shown instead of the lists, editing is off
    pub error: Option<String>,
    pub focus: Focus,
    pub rename: Option<Editor>,
    pub ai: Option<Editor>,
    pub ai_menu: bool,
    /// An AI destination is set (the menu item is off otherwise)
    pub ai_ready: bool,
    pub ai_busy: bool,
    pub out: Option<Output>,
    pub msg: Option<String>,
    /// Size in logical px before the UI scale (810 x 512 at first)
    pub w: f32,
    pub h: f32,
    /// A resize in progress: (mouse x, mouse y, width, height) at the press
    pub drag: Option<(f32, f32, f32, f32)>,
    pub running: bool,
    /// Where the window was drawn the last time (set by the drawing)
    pub top_left: std::cell::Cell<(f32, f32)>,
    /// UI scale and window size of the last drawing (the drag needs them)
    pub last: std::cell::Cell<(f32, f32, f32)>,
}

pub const W0: f32 = 810.0;
pub const H0: f32 = 512.0;
pub const MIN_W: f32 = 750.0;
pub const MIN_H: f32 = 350.0;
/// The height of the output pane under the code
const PANE_H: f32 = 124.0;

/// `Macro 3` after `Macro 1` and `Macro 2`: the biggest number in use plus
/// one, counting the English and the translated word (Euro-Office does the
/// same in `onCreateMacros`).
pub fn next_name(existing: &[String], words: &[&str], sep: &str) -> String {
    let mut max = 0u32;
    for n in existing {
        for w in words {
            if let Some(rest) = n.strip_prefix(w) {
                if let Ok(i) = rest.trim_start_matches(|c| c == ' ' || c == '_').parse::<u32>() {
                    max = max.max(i);
                }
            }
        }
    }
    format!("{}{}{}", words[words.len() - 1], sep, max + 1)
}

fn template_for(calc: bool, kind: Kind, name: &str) -> String {
    if kind == Kind::Func {
        return entry::template(entry::FUNCS, name);
    }
    if calc {
        return entry::template(entry::PLUGINS, name);
    }
    // A document macro runs from top to bottom on a copy of the open
    // document: `d` is the python-docx document (stage 3 replaces this)
    format!(
        "# {name}: a macro of this folder. It runs from top to bottom on a copy of the open document.\n\
         # d is the python-docx document; fill(name, value) writes into a named form field.\n\
         \n\
         print(\"{name}\")\n"
    )
}

impl MacroDialog {
    /// Reads the lists from the binder (and the installed packages).
    pub fn open(calc: bool, binder: Option<PathBuf>, ai_ready: bool) -> Self {
        let found = entry::discover_here_in(binder.as_deref());
        let mut d = MacroDialog {
            calc,
            binder,
            items: Vec::new(),
            sel: None,
            removed: Vec::new(),
            error: found.errors.first().cloned(),
            focus: Focus::Code,
            rename: None,
            ai: None,
            ai_menu: false,
            ai_ready,
            ai_busy: false,
            out: None,
            msg: None,
            w: W0,
            h: H0,
            drag: None,
            running: false,
            top_left: std::cell::Cell::new((0.0, 0.0)),
            last: std::cell::Cell::new((1.0, 1600.0, 1000.0)),
        };
        if d.error.is_some() {
            return d;
        }
        let groups: &[(Kind, &[&'static str])] = if calc {
            &[(Kind::Macro, &[entry::PLUGINS, entry::RIBBON]), (Kind::Func, &[entry::FUNCS])]
        } else {
            &[(Kind::Macro, &[entry::PLUGINS, entry::RIBBON])]
        };
        for (kind, gs) in groups {
            for g in gs.iter() {
                for e in found.group(g) {
                    let (dir, stem, text) = match &e.file {
                        Some(f) => (
                            f.parent().map(PathBuf::from).unwrap_or_default(),
                            f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                            std::fs::read_to_string(f).unwrap_or_default(),
                        ),
                        None => (PathBuf::new(), e.name.clone(), String::new()),
                    };
                    d.items.push(Item {
                        kind: *kind,
                        group: g,
                        name: e.name.clone(),
                        orig: Some(e.clone()),
                        edit: PyEdit::new(dir, stem, &text),
                        readonly: !e.binder || e.file.is_none(),
                    });
                }
            }
        }
        // Macros before functions, as the two lists are drawn
        d.items.sort_by_key(|i| i.kind == Kind::Func);
        d.sel = d.items.iter().position(|i| i.kind == Kind::Macro).or(if d.items.is_empty() { None } else { Some(0) });
        d
    }

    pub fn list(&self, kind: Kind) -> Vec<usize> {
        (0..self.items.len()).filter(|&i| self.items[i].kind == kind).collect()
    }

    pub fn selected(&self) -> Option<&Item> {
        self.sel.and_then(|i| self.items.get(i))
    }

    /// The code editor of the selected item while the keys go to the code.
    pub fn code_mut(&mut self) -> Option<&mut PyEdit> {
        if self.focus != Focus::Code || self.error.is_some() {
            return None;
        }
        let i = self.sel?;
        let it = self.items.get_mut(i)?;
        if it.readonly {
            return None;
        }
        Some(&mut it.edit)
    }

    /// The editor that takes the typing now (never absent: an empty one stands in).
    pub fn editor_mut(&mut self) -> &mut Editor {
        match self.focus {
            Focus::Rename if self.rename.is_some() => self.rename.as_mut().unwrap(),
            Focus::Ai if self.ai.is_some() => self.ai.as_mut().unwrap(),
            _ => {
                let i = self.sel.filter(|i| *i < self.items.len());
                match i {
                    Some(i) => &mut self.items[i].edit.ed,
                    None => {
                        // No item: typing has nowhere to go; a dummy keeps the type simple
                        self.rename.get_or_insert_with(|| Editor::new(""))
                    }
                }
            }
        }
    }

    pub fn editor_ref(&self) -> &Editor {
        static EMPTY: std::sync::OnceLock<Editor> = std::sync::OnceLock::new();
        match self.focus {
            Focus::Rename if self.rename.is_some() => self.rename.as_ref().unwrap(),
            Focus::Ai if self.ai.is_some() => self.ai.as_ref().unwrap(),
            _ => match self.sel.and_then(|i| self.items.get(i)) {
                Some(it) => &it.edit.ed,
                None => EMPTY.get_or_init(|| Editor::new("")),
            },
        }
    }

    /// True when a text window is open over the dialog (the code does not take keys).
    pub fn modal(&self) -> bool {
        self.rename.is_some() || self.ai.is_some()
    }

    fn names(&self, kind: Kind) -> Vec<String> {
        self.items.iter().filter(|i| i.kind == kind).map(|i| i.name.clone()).collect()
    }

    fn need_binder(&mut self) -> Result<(), Eff> {
        if self.binder.is_none() {
            return Err(Eff::Status(crate::t!("macros_save_document_first").to_string()));
        }
        Ok(())
    }

    /// A new item with its template, selected.
    pub fn add(&mut self, kind: Kind) -> Result<(), Eff> {
        self.need_binder()?;
        let name = match kind {
            Kind::Macro => next_name(&self.names(kind), &["Macro", crate::t!("macro_macro")], " "),
            // A function name is an identifier: no space
            Kind::Func => next_name(
                &self.names(kind),
                &["Custom_function", &crate::t!("macro_custom_function").replace(' ', "_")],
                "_",
            ),
        };
        let text = template_for(self.calc, kind, &name);
        self.push_new(kind, entry::PLUGINS, name, &text);
        Ok(())
    }

    fn push_new(&mut self, kind: Kind, group: &'static str, name: String, text: &str) {
        let group = if kind == Kind::Func { entry::FUNCS } else { group };
        let dir = self.binder.clone().unwrap_or_default().join(entry::PACKAGE);
        let stem: String = name.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        let mut edit = PyEdit::new(dir, stem, text);
        edit.saved = String::new();
        self.items.push(Item { kind, group, name, orig: None, edit, readonly: false });
        // Keep the macros before the functions
        let new = self.items.len() - 1;
        let at = if kind == Kind::Macro {
            self.items.iter().position(|i| i.kind == Kind::Func).unwrap_or(new)
        } else {
            new
        };
        let it = self.items.remove(new);
        self.items.insert(at, it);
        self.sel = Some(at);
        self.out = None;
        self.focus = Focus::Code;
    }

    /// Copy: the same code under `<name>_copy` (Euro-Office does the same).
    pub fn copy(&mut self) -> Result<(), Eff> {
        self.need_binder()?;
        let Some(it) = self.selected() else { return Ok(()) };
        let (kind, group, from) = (it.kind, it.group, it.name.clone());
        let mut to = format!("{from}_copy");
        let names = self.names(kind);
        let mut n = 2;
        while names.contains(&to) {
            to = format!("{from}_copy{n}");
            n += 1;
        }
        let mut text = it.edit.ed.text().to_string();
        if kind == Kind::Func {
            text = text.replace(&format!("def {from}("), &format!("def {to}("));
        }
        self.push_new(kind, group, to, &text);
        Ok(())
    }

    pub fn begin_rename(&mut self) {
        if let Some(it) = self.selected() {
            if it.readonly {
                self.msg = Some(crate::t!("macro_dlg_installed").to_string());
                return;
            }
            let mut ed = Editor::new(&it.name);
            ed.select_all();
            self.rename = Some(ed);
            self.focus = Focus::Rename;
        }
    }

    /// Takes the new name. An empty name is refused (Euro-Office: `allowBlank: false`).
    pub fn finish_rename(&mut self) {
        let Some(ed) = self.rename.take() else { return };
        self.focus = Focus::Code;
        let new = ed.text().trim().to_string();
        let Some(i) = self.sel else { return };
        if new.is_empty() || new == self.items[i].name {
            return;
        }
        let kind = self.items[i].kind;
        if self.items.iter().enumerate().any(|(j, o)| j != i && o.kind == kind && o.name == new) {
            self.msg = Some(crate::tf!("cannot_create", format!("\"{new}\" already exists")).to_string());
            return;
        }
        if kind == Kind::Func {
            let old = self.items[i].name.clone();
            let t = self.items[i].edit.ed.text().replace(&format!("def {old}("), &format!("def {new}("));
            if t != self.items[i].edit.ed.text() {
                self.items[i].edit.ed = Editor::new(&t);
                self.items[i].edit.ed.move_to(0, false);
            }
        }
        self.items[i].name = new;
    }

    /// Delete. Euro-Office asks nothing; the file goes only when Save is pressed.
    pub fn delete(&mut self) {
        let Some(i) = self.sel else { return };
        if self.items[i].readonly {
            self.msg = Some(crate::t!("macro_dlg_installed").to_string());
            return;
        }
        let it = self.items.remove(i);
        if let Some(o) = it.orig {
            self.removed.push(o);
        }
        let kind = it.kind;
        // The next one of the same list, else the one before, else nothing
        let same = self.list(kind);
        self.sel = same.iter().copied().find(|&j| j >= i).or(same.last().copied()).or_else(|| {
            if self.items.is_empty() { None } else { Some(0) }
        });
        self.out = None;
    }

    /// Writes one item (its file, and its line of `pyproject.toml`). Returns
    /// the entry that runs it.
    pub fn save_item(&mut self, i: usize) -> Result<Entry, String> {
        let calc = self.calc;
        let Some(b) = self.binder.clone() else {
            return Err(crate::t!("macros_save_document_first").to_string());
        };
        let it = &mut self.items[i];
        if it.readonly {
            return it.orig.clone().ok_or_else(|| "no entry".to_string());
        }
        let text = it.edit.ed.text().to_string();
        let e = match &it.orig {
            None => {
                if !calc && it.kind == Kind::Macro {
                    entry::add_script_entry(&b, it.group, &it.name, &text)?
                } else {
                    entry::add_entry(&b, it.group, &it.name, Some(&text))?
                }
            }
            Some(o) => {
                let mut e = o.clone();
                if o.name != it.name {
                    e = entry::rename_entry(&b, it.group, &o.name, &it.name)?;
                }
                if let Some(f) = &e.file {
                    if !it.edit.dirty() && o.name == it.name {
                        // nothing to write
                    } else {
                        std::fs::write(f, &text).map_err(|er| format!("{}: {er}", f.display()))?;
                    }
                }
                e
            }
        };
        if let Some(f) = &e.file {
            it.edit.dir = f.parent().map(PathBuf::from).unwrap_or_default();
            it.edit.name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        }
        it.edit.saved = text;
        it.orig = Some(e.clone());
        Ok(e)
    }

    /// Save: deletions first, then every changed item. Returns how many were written.
    pub fn save_all(&mut self) -> Result<usize, String> {
        let Some(b) = self.binder.clone() else {
            return Ok(0);
        };
        let mut n = 0;
        for o in std::mem::take(&mut self.removed) {
            entry::delete_entry(&b, &o.group, &o.name)?;
            n += 1;
        }
        for i in 0..self.items.len() {
            if self.items[i].readonly || !self.items[i].dirty() {
                continue;
            }
            self.save_item(i)?;
            n += 1;
        }
        Ok(n)
    }

    /// The error line of a traceback, for the file of the selected item.
    pub fn error_line_of(&self, stderr: &str) -> Option<usize> {
        let it = self.selected()?;
        let stem = format!("{}.py", it.edit.name);
        let mut line = None;
        for l in stderr.lines() {
            // `  File "…/macros/x.py", line 7, in main`
            if let Some(p) = l.trim_start().strip_prefix("File \"") {
                if let Some((path, rest)) = p.split_once("\", line ") {
                    if path.ends_with(&stem) {
                        let n: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if let Ok(n) = n.parse::<usize>() {
                            line = Some(n.saturating_sub(1));
                        }
                    }
                }
            }
        }
        line
    }

    /// Fills the pane after a run. `stdout`/`stderr` are what the process wrote.
    pub fn set_result(&mut self, ok: bool, stdout: &str, stderr: &str, show: bool) {
        self.set_result_at(ok, stdout, stderr, show, None);
    }

    /// Like [`Self::set_result`], with the error line (0-based, in the macro's file)
    /// when the caller knows it better than the traceback does (a macro that runs
    /// inside a generated script leaves no frame of its own file).
    pub fn set_result_at(&mut self, ok: bool, stdout: &str, stderr: &str, show: bool, line: Option<usize>) {
        self.running = false;
        if ok && !show {
            self.out = None;
            return;
        }
        let mut text = stdout.trim_end().to_string();
        if !stderr.trim().is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(stderr.trim_end());
        }
        let err_line = if ok { None } else { line.or_else(|| self.error_line_of(stderr)) };
        self.out = Some(Output { text, err_line, failed: !ok });
    }

    /// The AI answer: a new macro of the dialog (not written until Save).
    pub fn add_generated(&mut self, code: &str) -> Result<(), Eff> {
        self.need_binder()?;
        let name = next_name(&self.names(Kind::Macro), &["Macro", crate::t!("macro_macro")], " ");
        self.push_new(Kind::Macro, entry::PLUGINS, name, code);
        Ok(())
    }

    /// One press or key. Returns what the application has to do.
    pub fn act(&mut self, a: Act) -> Vec<Eff> {
        self.msg = None;
        let mut fx = Vec::new();
        // A text window over the dialog takes only its own acts
        if self.modal()
            && !matches!(a, Act::RenameOk | Act::RenameCancel | Act::AiOk | Act::AiCancel | Act::Noop | Act::Drag(..) | Act::DragEnd)
        {
            return fx;
        }
        match a {
            Act::Noop => {}
            Act::Select(i) => {
                if i < self.items.len() {
                    self.sel = Some(i);
                    self.out = None;
                    self.focus = Focus::Code;
                }
                self.ai_menu = false;
            }
            Act::Add(k) => {
                self.ai_menu = false;
                if self.error.is_none() {
                    if let Err(e) = self.add(k) {
                        fx.push(e);
                    }
                }
            }
            Act::AiMenu => self.ai_menu = !self.ai_menu && self.ai_ready,
            Act::AiOpen => {
                self.ai_menu = false;
                if self.ai_ready && !self.ai_busy {
                    match self.need_binder() {
                        Ok(()) => {
                            self.ai = Some(Editor::new(""));
                            self.focus = Focus::Ai;
                        }
                        Err(e) => fx.push(e),
                    }
                }
            }
            Act::AiCancel => {
                self.ai = None;
                self.focus = Focus::Code;
            }
            Act::AiOk => {
                if let Some(ed) = self.ai.take() {
                    self.focus = Focus::Code;
                    let q = ed.text().trim().to_string();
                    if !q.is_empty() {
                        self.ai_busy = true;
                        fx.push(Eff::Ai(q));
                    }
                }
            }
            Act::Undo => {
                if let Some(p) = self.code_mut() {
                    p.ed.undo();
                    p.follow();
                }
            }
            Act::Redo => {
                if let Some(p) = self.code_mut() {
                    p.ed.redo();
                    p.follow();
                }
            }
            Act::Run | Act::Debug => {
                self.ai_menu = false;
                if self.running || self.error.is_some() {
                    return fx;
                }
                let Some(i) = self.sel else { return fx };
                if self.items[i].kind == Kind::Func {
                    return fx; // `lock-for-function`: a function is not run from here
                }
                match self.save_item(i) {
                    Ok(e) => {
                        self.running = true;
                        self.out = None;
                        fx.push(Eff::Run { entry: Box::new(e), debug: a == Act::Debug });
                    }
                    Err(e) => fx.push(Eff::Status(e)),
                }
            }
            Act::Copy => {
                if let Err(e) = self.copy() {
                    fx.push(e);
                }
            }
            Act::Rename => self.begin_rename(),
            Act::RenameOk => self.finish_rename(),
            Act::RenameCancel => {
                self.rename = None;
                self.focus = Focus::Code;
            }
            Act::Delete => self.delete(),
            Act::Save => match self.save_all() {
                Ok(_) => {
                    fx.push(Eff::Saved);
                    fx.push(Eff::Status(crate::t!("macro_dlg_saved").to_string()));
                    fx.push(Eff::Close);
                }
                Err(e) => {
                    self.msg = Some(e.clone());
                    fx.push(Eff::Status(e));
                }
            },
            Act::Cancel => fx.push(Eff::Close),
            Act::Resize(x, y) => self.drag = Some((x, y, self.w, self.h)),
            Act::Drag(x, y) => {
                let (us, vw, vh) = self.last.get();
                self.drag_to(x, y, us, (vw - 8.0) / us, (vh - 8.0) / us);
            }
            Act::DragEnd => self.drag = None,
        }
        fx
    }

    /// The Enter key: where it goes depends on the focus.
    pub fn enter(&mut self) -> Vec<Eff> {
        match self.focus {
            Focus::Rename => self.act(Act::RenameOk),
            Focus::Ai => self.act(Act::AiOk),
            Focus::Code => {
                if let Some(p) = self.code_mut() {
                    p.newline();
                }
                Vec::new()
            }
        }
    }

    /// The Escape key: the window on top first, then the dialog.
    pub fn escape(&mut self) -> Vec<Eff> {
        if self.ai_menu {
            self.ai_menu = false;
            return Vec::new();
        }
        match self.focus {
            Focus::Rename => self.act(Act::RenameCancel),
            Focus::Ai => self.act(Act::AiCancel),
            Focus::Code => self.act(Act::Cancel),
        }
    }

    /// Mouse move while the grip is held.
    pub fn drag_to(&mut self, x: f32, y: f32, us: f32, max_w: f32, max_h: f32) {
        if let Some((x0, y0, w0, h0)) = self.drag {
            self.w = (w0 + (x - x0) / us).clamp(MIN_W, max_w.max(MIN_W));
            self.h = (h0 + (y - y0) / us).clamp(MIN_H, max_h.max(MIN_H));
        }
    }

    /// Lines of code that fit now (the output pane takes some).
    pub fn view_lines(&self) -> usize {
        let pane = if self.out.is_some() { PANE_H + 10.0 } else { 0.0 };
        (((self.h - 34.0 - 37.0 - 44.0 - pane) / 18.0).floor() as usize).max(3)
    }
}

/// The line of the macro's own file for an error inside a generated script: the
/// last frame of `script_name` in the traceback, minus the lines the script puts
/// before the macro's first line (`offset`). 0-based; `None` when it does not fall
/// inside the macro.
pub fn line_in_script(stderr: &str, script_name: &str, offset: usize, macro_lines: usize) -> Option<usize> {
    let mut n = None;
    for l in stderr.lines() {
        if let Some(p) = l.trim_start().strip_prefix("File \"") {
            if let Some((path, rest)) = p.split_once("\", line ") {
                if path.ends_with(script_name) {
                    let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    n = d.parse::<usize>().ok();
                }
            }
        }
    }
    let k = n?.checked_sub(offset)?;
    (k >= 1 && k <= macro_lines + 1).then(|| k - 1)
}

// ---------- writing a macro with the AI ----------

/// The system text for the AI. The macro is a file of the folder: calc's has
/// `def main()`; writer's runs from top to bottom (stage 3 changes that).
pub fn ai_system(calc: bool) -> String {
    let how = if calc {
        "The file defines `def main():`, which runs when the macro is run. \
         Start with `from officework import calc as xw`; `book = xw.Book.attach()` gives the \
         workbook that is open, `sheet = book.sheets.active` its sheet, and \
         `sheet.range(\"A1\").value` reads and writes a cell or a range (a list of rows). "
    } else {
        "The code runs from top to bottom on a copy of the open document. \
         `d` is the python-docx Document; do not write `import docx`, `Document()` or `d.save()`. \
         Named form fields are written with fill(name, value) and read with extract(name); \
         fields() lists (name, value); render(dict) fills a {{member}} template. \
         Walk tables with `for row in tb.rows: for c in row.cells:`, never `tb.cell(i, j)` in a loop. "
    };
    format!(
        "You write a macro for an office application. Return only Python code, with no \
         explanation and no code fence. {how}\
         Write comments in the language of the request. The macro cannot use the network. \
         Finish with a print() that says in one line what was done. When the request cannot be \
         done or is dangerous, raise SystemExit(\"reason\") instead."
    )
}

/// The code of an answer: a code fence around it is taken off.
pub fn strip_code_fence(s: &str) -> String {
    let t = s.trim();
    let Some(rest) = t.strip_prefix("```") else {
        return t.to_string();
    };
    // The first line (```python) goes, and the closing ```
    let body = rest.split_once('\n').map(|(_, b)| b).unwrap_or("");
    body.trim_end().trim_end_matches("```").trim_end().to_string()
}

/// What to do with the AI's answer. With the dialog open the macro is added
/// to it (written when Save is pressed); without it the macro goes straight
/// into the binder as a new entry. Returns the message for the status bar.
pub fn finish_ai(
    dlg: Option<&mut MacroDialog>,
    calc: bool,
    binder: Option<PathBuf>,
    answer: Result<String, String>,
) -> String {
    if let Some(d) = dlg.as_deref() {
        let _ = d;
    }
    let mut dlg = dlg;
    if let Some(d) = dlg.as_deref_mut() {
        d.ai_busy = false;
    }
    let code = match answer {
        Ok(a) => strip_code_fence(&a),
        Err(e) => return format!("AI: {e}"),
    };
    if code.trim().is_empty() {
        return crate::t!("ai_script_empty_nothing").to_string();
    }
    if let Some(d) = dlg {
        return match d.add_generated(&code) {
            Ok(()) => crate::t!("macro_dlg_ai_added").to_string(),
            Err(Eff::Status(s)) => s,
            Err(_) => String::new(),
        };
    }
    let Some(b) = binder else {
        return crate::t!("macros_save_document_first").to_string();
    };
    let found = entry::discover_here_in(Some(&b));
    let mut n = 1;
    let name = loop {
        let name = format!("{} {n}", crate::t!("macro_macro"));
        if found.get(entry::PLUGINS, &name).is_none() {
            break name;
        }
        n += 1;
    };
    let r = if calc {
        entry::add_entry(&b, entry::PLUGINS, &name, Some(&code))
    } else {
        entry::add_script_entry(&b, entry::PLUGINS, &name, &code)
    };
    match r {
        Ok(e) => crate::tf!("script_placed_read_first", e.file.unwrap_or_default().display()).to_string(),
        Err(e) => crate::tf!("cant_place_script", e).to_string(),
    }
}

// ---------- driving from outside (the API's `press` with an `md:` id) ----------

/// Presses a part of the dialog by name, for the checks that cannot click:
/// `md:add`, `md:addfn`, `md:select:N`, `md:type:TEXT` (into whatever takes the
/// keys), `md:enter`, `md:escape`, and the names of the buttons (`undo`, `redo`,
/// `run`, `debug`, `copy`, `rename`, `delete`, `save`, `cancel`, `aimenu`,
/// `aiopen`, `aiok`, `aicancel`, `renameok`, `renamecancel`).
pub fn drive(d: &mut MacroDialog, cmd: &str) -> Result<Vec<Eff>, String> {
    let cmd = cmd.strip_prefix("md:").unwrap_or(cmd);
    if let Some(n) = cmd.strip_prefix("select:") {
        let i: usize = n.parse().map_err(|_| format!("not a number: {n}"))?;
        return Ok(d.act(Act::Select(i)));
    }
    if let Some(t) = cmd.strip_prefix("type:") {
        d.editor_mut().insert(t);
        return Ok(Vec::new());
    }
    let a = match cmd {
        "add" => Act::Add(Kind::Macro),
        "addfn" => Act::Add(Kind::Func),
        "undo" => Act::Undo,
        "redo" => Act::Redo,
        "run" => Act::Run,
        "debug" => Act::Debug,
        "copy" => Act::Copy,
        "rename" => Act::Rename,
        "renameok" => Act::RenameOk,
        "renamecancel" => Act::RenameCancel,
        "delete" => Act::Delete,
        "save" => Act::Save,
        "cancel" => Act::Cancel,
        "aimenu" => Act::AiMenu,
        "aiopen" => Act::AiOpen,
        "aiok" => Act::AiOk,
        "aicancel" => Act::AiCancel,
        "enter" => return Ok(d.enter()),
        "escape" => return Ok(d.escape()),
        other => return Err(format!("no such part of the macros dialog: {other}")),
    };
    Ok(d.act(a))
}

impl MacroDialog {
    /// What a check reads: the lists, the selected one with its code, the pane.
    pub fn state_json(&self) -> String {
        let q = |s: &str| format!("{:?}", s);
        let items: Vec<String> = self
            .items
            .iter()
            .map(|i| {
                format!(
                    "{{\"name\":{},\"kind\":{},\"dirty\":{},\"saved\":{}}}",
                    q(&i.name),
                    q(if i.kind == Kind::Func { "func" } else { "macro" }),
                    i.dirty(),
                    i.orig.is_some()
                )
            })
            .collect();
        let sel = self.selected().map(|i| q(i.edit.ed.text())).unwrap_or_else(|| "null".into());
        let out = match &self.out {
            Some(o) => format!(
                "{{\"text\":{},\"failed\":{},\"err_line\":{}}}",
                q(&o.text),
                o.failed,
                o.err_line.map(|n| n.to_string()).unwrap_or_else(|| "null".into())
            ),
            None => "null".into(),
        };
        format!(
            "{{\"items\":[{}],\"sel\":{},\"code\":{},\"out\":{},\"error\":{},\"running\":{},\"ai_ready\":{},\"modal\":{},\"w\":{},\"h\":{}}}",
            items.join(","),
            self.sel.map(|n| n.to_string()).unwrap_or_else(|| "null".into()),
            sel,
            out,
            self.error.as_deref().map(q).unwrap_or_else(|| "null".into()),
            self.running,
            self.ai_ready,
            self.modal(),
            self.w,
            self.h
        )
    }
}

// ---------- drawing ----------

/// Colours of the dialog, taken from the theme of the application.
pub struct Look {
    pub bg: Rgba,
    pub head: Rgba,
    pub border: Rgba,
    pub fg: Rgba,
    pub dim: Rgba,
    pub hover: Rgba,
    pub sel: Rgba,
    pub accent: Rgba,
    pub danger: Rgba,
    pub dark: bool,
}

/// The width of a caption at 11px (an estimate: the header collapses its captions by it)
fn caption_w(s: &str) -> f32 {
    s.chars().map(|c| if c.is_ascii() { 5.8 } else { 11.0 }).sum::<f32>()
}

fn icon_button<V: gpui::Render>(
    look: &Look,
    us: f32,
    id: &str,
    icon: &'static str,
    caption: Option<&str>,
    tip: &str,
    on: bool,
    cx: &mut Context<V>,
    act: Act,
    send: impl Fn(&mut V, Act, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let hover = look.hover;
    let fg = if on { look.fg } else { look.dim };
    let mut b = div()
        .id(SharedString::from(id.to_string()))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .h(px(us * 28.0))
        .px(px(us * 4.0))
        .rounded_sm()
        .text_size(px(us * 11.0))
        .text_color(fg)
        .when(on, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
        .child(gpui::svg().path(SharedString::from(format!("icons/{icon}.svg"))).size(px(us * 20.0)).flex_none().text_color(fg));
    if let Some(c) = caption {
        b = b.child(SharedString::from(c.to_string()));
    }
    let _ = tip;
    if on {
        b = b.on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                send(v, act.clone(), cx);
                cx.notify();
            }),
        );
    }
    b.into_any_element()
}

fn separator_h(look: &Look) -> gpui::Div {
    div().w_full().h(px(1.0)).flex_none().bg(look.border)
}

fn code_lines(look: &Look, p: &PyEdit, us: f32, font: SharedString, err: Option<usize>, shown: usize, readonly: bool) -> AnyElement {
    let lines = p.lines();
    let (crow, ccol) = p.caret();
    let last = (p.top + shown).min(lines.len());
    let mut body = div().flex().flex_col().flex_1().min_h(px(0.0)).overflow_hidden().font_family(font).text_size(px(us * 12.5));
    for (i, line) in lines[p.top.min(lines.len())..last].iter().enumerate() {
        let row = p.top + i;
        let bad = err == Some(row);
        let mut ln = div().flex().flex_row().items_start().h(px(us * 18.0)).flex_none();
        ln = ln.child(
            div()
                .w(px(us * 38.0))
                .flex_none()
                .pr_2()
                .text_color(if bad { look.danger } else if row == crow { look.accent } else { look.dim })
                .child(SharedString::from(format!("{:>3}", row + 1))),
        );
        let mut text = (*line).to_string();
        if row == crow && !readonly {
            let at = ccol.min(text.len());
            text.insert(at, '|');
        }
        let mut code = div().flex().flex_row().whitespace_nowrap().overflow_hidden();
        for (frag, tok) in colorize(&text) {
            let c = if look.dark && tok == crate::pyedit::Tok::Plain { look.fg } else { tok_color(tok) };
            code = code.child(div().flex_none().text_color(c).child(SharedString::from(frag)));
        }
        ln = ln.child(code);
        if bad {
            ln = ln.bg(rgb(0xFBE3E1));
        } else if row == crow && !readonly {
            ln = ln.bg(look.hover);
        }
        body = body.child(ln);
    }
    body.into_any_element()
}

fn text_box(look: &Look, us: f32, ed: &Editor, multi: bool, h: f32, placeholder: &str) -> AnyElement {
    let t = ed.text().to_string();
    let at = ed.cursor().min(t.len());
    let mut shown = t.clone();
    shown.insert(at, '|');
    let mut b = div()
        .w_full()
        .h(px(us * h))
        .px_2()
        .py_1()
        .border_1()
        .border_color(look.accent)
        .rounded_sm()
        .bg(look.bg)
        .text_size(px(us * 12.0))
        .text_color(look.fg)
        .overflow_hidden();
    if multi {
        b = b.flex().flex_col();
        if t.is_empty() {
            // The caret and the hint share the first line
            b = b.child(
                div()
                    .flex()
                    .flex_row()
                    .child("|")
                    .child(div().text_color(look.dim).child(SharedString::from(placeholder.to_string()))),
            );
        } else {
            for l in shown.split('\n') {
                b = b.child(div().child(SharedString::from(l.to_string())));
            }
        }
    } else {
        b = b.whitespace_nowrap().child(SharedString::from(shown));
    }
    b.into_any_element()
}

fn dlg_button<V: gpui::Render>(
    look: &Look,
    us: f32,
    id: &str,
    label: &str,
    primary: bool,
    cx: &mut Context<V>,
    act: Act,
    send: impl Fn(&mut V, Act, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let (bg, fg, hover) = if primary {
        (look.accent, rgb(0xFFFFFF), look.accent)
    } else {
        (look.bg, look.fg, look.hover)
    };
    div()
        .id(SharedString::from(id.to_string()))
        .flex_none()
        .w(px(us * 86.0))
        .h(px(us * 22.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .border_1()
        .border_color(if primary { look.accent } else { look.border })
        .bg(bg)
        .text_color(fg)
        .text_size(px(us * 11.0))
        .cursor_pointer()
        .hover(move |s| s.bg(hover).opacity(0.9))
        .child(SharedString::from(label.to_string()))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                send(v, act.clone(), cx);
                cx.notify();
            }),
        )
        .into_any_element()
}

/// The monospace face of the machine; one where a Japanese letter is twice as wide as a half-width one comes first
fn mono_family() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(windows) {
        "Consolas"
    } else {
        "Noto Sans Mono CJK JP"
    }
}

/// The window over the application. `view` is the size of the application
/// window in px. `send` is called for every press.
pub fn view<V: gpui::Render>(
    d: &MacroDialog,
    look: &Look,
    us: f32,
    _font: SharedString,
    view: (f32, f32),
    cx: &mut Context<V>,
    send: impl Fn(&mut V, Act, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    // Code is drawn in a monospace face whatever the document's font is
    let font: SharedString = mono_family().into();
    let w = (d.w * us).min(view.0 - 8.0).max(200.0);
    let h = (d.h * us).min(view.1 - 8.0).max(200.0);
    let (x0, y0) = ((view.0 - w) / 2.0, ((view.1 - h) / 2.0).max(0.0));
    d.top_left.set((x0, y0));
    d.last.set((us, view.0, view.1));
    let left_w = (w * 0.30).max(us * 230.0);
    let right_w = w - left_w - 1.0;
    let s = send.clone();

    // ---- the lists ----
    let list_of = |kind: Kind, cx: &mut Context<V>| -> AnyElement {
        let mut col = div().flex().flex_col().flex_1().min_h(px(0.0)).overflow_hidden().px(px(us * 4.0)).pt(px(us * 2.0));
        for i in d.list(kind) {
            let it = &d.items[i];
            let on = d.sel == Some(i);
            let hover = look.hover;
            let send = send.clone();
            col = col.child(
                div()
                    .id(SharedString::from(format!("md-item-{i}")))
                    .flex_none()
                    .mt(px(us * 2.0))
                    .px(px(us * 8.0))
                    .py(px(us * 6.0))
                    .rounded_sm()
                    .text_size(px(us * 12.0))
                    .text_color(look.fg)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .cursor_pointer()
                    .bg(if on { look.sel } else { look.bg })
                    .when(!on, |s| s.hover(move |st| st.bg(hover)))
                    .child(SharedString::from(it.name.clone()))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            send(v, Act::Select(i), cx);
                            cx.notify();
                        }),
                    ),
            );
        }
        col.into_any_element()
    };
    let head = |label: String, buttons: Vec<AnyElement>| -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .justify_between()
            .px(px(us * 12.0))
            .py(px(us * 7.0))
            .child(div().text_size(px(us * 12.0)).font_weight(gpui::FontWeight::BOLD).text_color(look.fg).child(SharedString::from(label)))
            .child(div().flex().flex_row().items_center().gap(px(us * 6.0)).children(buttons))
            .into_any_element()
    };
    let fmt_tip = |k: &str| k.to_string();
    let _ = fmt_tip;
    let usable = d.error.is_none();
    let mut macro_btns = Vec::new();
    macro_btns.push(icon_button(look, us, "md-ai", "macro-ai", None, crate::t!("macro_tip_ai"), usable && d.ai_ready, cx, Act::AiMenu, send.clone()));
    macro_btns.push(icon_button(look, us, "md-add", "macro-add", None, crate::t!("macro_tip_add"), usable, cx, Act::Add(Kind::Macro), send.clone()));
    let macros_menu = div()
        .flex()
        .flex_col()
        .h(px(if d.calc { (h - us * 34.0 - us * 37.0) / 2.0 } else { h - us * 34.0 - us * 37.0 }))
        .overflow_hidden()
        .child(head(crate::t!("macro_macros").to_string(), macro_btns))
        .child(separator_h(look))
        .child(list_of(Kind::Macro, cx));
    let mut left = div().flex().flex_col().flex_none().w(px(left_w)).h_full().overflow_hidden().child(macros_menu);
    if d.calc {
        let narrow = caption_w(crate::t!("macro_custom_functions")) * us + us * 60.0 > left_w;
        let label = if narrow { crate::t!("macro_functions") } else { crate::t!("macro_custom_functions") };
        let fbtn = icon_button(look, us, "md-fadd", "macro-add", None, crate::t!("macro_tip_fn_add"), usable, cx, Act::Add(Kind::Func), send.clone());
        left = left.child(separator_h(look)).child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(head(label.to_string(), vec![fbtn]))
                .child(separator_h(look))
                .child(list_of(Kind::Func, cx)),
        );
    }

    // ---- the right side ----
    let sel_kind = d.selected().map(|i| i.kind);
    let has = d.selected().is_some() && usable;
    let editable = d.selected().is_some_and(|i| !i.readonly) && usable;
    let is_macro = sel_kind == Some(Kind::Macro);
    let is_fn = sel_kind == Some(Kind::Func);
    let words = [
        (crate::t!("macro_run"), "macro-run", Act::Run, "md-run", crate::t!("macro_tip_run"), has && is_macro),
        (crate::t!("macro_debug"), "macro-debug", Act::Debug, "md-debug", crate::t!("macro_tip_debug"), has && is_macro),
        (crate::t!("macro_copy"), "copy", Act::Copy, "md-copy", if is_fn { crate::t!("macro_tip_fn_copy") } else { crate::t!("macro_tip_copy") }, has),
        (crate::t!("macro_rename"), "macro-rename", Act::Rename, "md-rename", if is_fn { crate::t!("macro_tip_fn_rename") } else { crate::t!("macro_tip_rename") }, has),
        (crate::t!("macro_delete"), "macro-delete", Act::Delete, "md-delete", if is_fn { crate::t!("macro_tip_fn_delete") } else { crate::t!("macro_tip_delete") }, has),
    ];
    // Captions go away from the first button to the last as the window narrows
    // (Euro-Office: `calcHeaderBreakpoints` / `collapseHeaderItems`)
    // undo and redo, the paddings of the row, then icon + gap + caption for the other five
    let fixed = 28.0 * 2.0 + 24.0 + 8.0 * 6.0;
    let full: f32 = words.iter().map(|w| 20.0 + 8.0 + 4.0 + caption_w(w.0)).sum::<f32>() + fixed;
    let room = right_w / us;
    let mut collapsed = 0;
    while room < full - (0..collapsed).map(|k| caption_w(words[k].0) + 4.0).sum::<f32>() && collapsed < words.len() {
        collapsed += 1;
    }
    let mut bar = div().flex().flex_row().items_center().flex_none().px(px(us * 12.0)).py(px(us * 7.0)).gap(px(us * 8.0));
    bar = bar.child(icon_button(look, us, "md-undo", "undo", None, crate::t!("macro_tip_undo"), editable, cx, Act::Undo, send.clone()));
    bar = bar.child(icon_button(look, us, "md-redo", "redo", None, crate::t!("macro_tip_redo"), editable, cx, Act::Redo, send.clone()));
    for (k, (cap, icon, act, id, tip, on)) in words.into_iter().enumerate() {
        let c = if k < collapsed { None } else { Some(cap) };
        // A button that does not apply to the selected item is not drawn
        // (Euro-Office hides run and debug for a custom function)
        if is_fn && (act == Act::Run || act == Act::Debug) {
            continue;
        }
        bar = bar.child(icon_button(look, us, id, icon, c, tip, on, cx, act, send.clone()));
    }

    let mut right = div().flex().flex_col().flex_1().min_w(px(0.0)).h_full().overflow_hidden().child(bar).child(separator_h(look));
    if let Some(err) = &d.error {
        right = right.child(
            div()
                .p(px(us * 12.0))
                .text_size(px(us * 12.0))
                .text_color(look.danger)
                .child(SharedString::from(crate::tf!("macro_dlg_cant_read", err.clone()).to_string())),
        );
    } else if let Some(it) = d.selected() {
        let shown = d.view_lines();
        let err_line = d.out.as_ref().and_then(|o| o.err_line);
        let code = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .px(px(us * 6.0))
            .py(px(us * 4.0))
            .bg(look.bg)
            .child(code_lines(look, &it.edit, us, font.clone(), err_line, shown, it.readonly));
        right = right.child(code);
        if it.readonly {
            right = right.child(div().px(px(us * 12.0)).py(px(us * 2.0)).text_size(px(us * 11.0)).text_color(look.dim).child(SharedString::from(crate::t!("macro_dlg_installed").to_string())));
        }
        if let Some(o) = &d.out {
            right = right.child(separator_h(look)).child(
                div()
                    .flex_none()
                    .h(px(us * PANE_H))
                    .px(px(us * 12.0))
                    .py(px(us * 4.0))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(div().text_size(px(us * 11.0)).font_weight(gpui::FontWeight::BOLD).text_color(look.dim).child(SharedString::from(crate::t!("macro_dlg_output").to_string())))
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_hidden()
                            .font_family(font.clone())
                            .text_size(px(us * 11.5))
                            .text_color(if o.failed { look.danger } else { look.fg })
                            .children(tail_lines(&o.text, 5).into_iter().map(|l| div().child(SharedString::from(l)))),
                    ),
            );
        }
    }

    // ---- the whole window ----
    let title = div()
        .flex_none()
        .h(px(us * 34.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(look.head)
        .border_b_1()
        .border_color(look.border)
        .text_size(px(us * 12.0))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(look.fg)
        .relative()
        .child(SharedString::from(crate::t!("macro_title").to_string()))
        .child(
            div()
                .id("md-close")
                .absolute()
                .right(px(us * 8.0))
                .top(px(us * 7.0))
                .w(px(us * 20.0))
                .h(px(us * 20.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_sm()
                .cursor_pointer()
                .text_size(px(us * 15.0))
                .text_color(look.dim)
                .hover({
                    let hv = look.hover;
                    move |s| s.bg(hv)
                })
                .child("×")
                .on_mouse_down(gpui::MouseButton::Left, {
                    let s = s.clone();
                    cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        s(v, Act::Cancel, cx);
                        cx.notify();
                    })
                }),
        );
    let footer = div()
        .flex_none()
        .h(px(us * 37.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(us * 8.0))
        .child(dlg_button(look, us, "md-save", crate::t!("macro_save"), true, cx, Act::Save, send.clone()))
        .child(dlg_button(look, us, "md-cancel", crate::t!("macro_dlg_cancel"), false, cx, Act::Cancel, send.clone()));
    let grip = div()
        .id("md-grip")
        .absolute()
        .right(px(0.0))
        .bottom(px(0.0))
        .w(px(us * 14.0))
        .h(px(us * 14.0))
        .cursor(gpui::CursorStyle::ResizeUpLeftDownRight)
        .text_size(px(us * 10.0))
        .text_color(look.dim)
        .child("◢")
        .on_mouse_down(gpui::MouseButton::Left, {
            let s = s.clone();
            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                s(v, Act::Resize(f32::from(e.position.x), f32::from(e.position.y)), cx);
                cx.notify();
            })
        });

    let mut win = div()
        .absolute()
        .left(px(x0))
        .top(px(y0))
        .w(px(w))
        .h(px(h))
        .flex()
        .flex_col()
        .bg(look.bg)
        .border_1()
        .border_color(look.border)
        .rounded_md()
        .shadow_lg()
        .overflow_hidden()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(title)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .child(left)
                .child(div().w(px(1.0)).h_full().flex_none().bg(look.border))
                .child(right),
        )
        .child(separator_h(look))
        .child(footer)
        .child(grip);

    // The AI menu: one item, "create from description"
    if d.ai_menu {
        let on = d.ai_ready;
        let hover = look.hover;
        let send = send.clone();
        win = win.child(
            div()
                .absolute()
                .left(px(us * 12.0))
                .top(px(us * 34.0 + us * 36.0))
                .min_w(px(us * 180.0))
                .p(px(us * 2.0))
                .bg(look.bg)
                .border_1()
                .border_color(look.border)
                .rounded_md()
                .shadow_lg()
                .child(
                    div()
                        .id("md-ai-create")
                        .px(px(us * 12.0))
                        .py(px(us * 5.0))
                        .rounded_sm()
                        .text_size(px(us * 12.0))
                        .text_color(if on { look.fg } else { look.dim })
                        .when(on, |s| s.cursor_pointer().hover(move |st| st.bg(hover)))
                        .child(SharedString::from(crate::t!("macro_create_from_desc").to_string()))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                send(v, Act::AiOpen, cx);
                                cx.notify();
                            }),
                        ),
                ),
        );
    }

    // The two small windows over the dialog
    let small = |title: &str, body: AnyElement, ok: &str, ok_act: Act, cancel_act: Act, ww: f32, hh: f32, cx: &mut Context<V>| -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x00000033))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .w(px(us * ww))
                    .h(px(us * hh))
                    .flex()
                    .flex_col()
                    .bg(look.bg)
                    .border_1()
                    .border_color(look.border)
                    .rounded_md()
                    .shadow_lg()
                    .child(
                        div()
                            .flex_none()
                            .h(px(us * 34.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(look.head)
                            .border_b_1()
                            .border_color(look.border)
                            .text_size(px(us * 12.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(look.fg)
                            .child(SharedString::from(title.to_string())),
                    )
                    .child(div().flex_1().min_h(px(0.0)).p(px(us * 15.0)).child(body))
                    .child(
                        div()
                            .flex_none()
                            .h(px(us * 40.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(us * 8.0))
                            .child(dlg_button(look, us, "md-small-ok", ok, true, cx, ok_act, send.clone()))
                            .child(dlg_button(look, us, "md-small-cancel", crate::t!("macro_dlg_cancel"), false, cx, cancel_act, send.clone())),
                    ),
            )
            .into_any_element()
    };
    let mut root = div()
        .absolute()
        .inset_0()
        .bg(gpui::rgba(0x00000033))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(d.drag.is_some(), |r| {
            let (s1, s2) = (s.clone(), s.clone());
            r.on_mouse_move(cx.listener(move |v, e: &gpui::MouseMoveEvent, _, cx| {
                s1(v, Act::Drag(f32::from(e.position.x), f32::from(e.position.y)), cx);
                cx.notify();
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(move |v, _: &gpui::MouseUpEvent, _, cx| {
                    s2(v, Act::DragEnd, cx);
                    cx.notify();
                }),
            )
        })
        .child(win);
    if let Some(ed) = &d.rename {
        root = root.child(small(
            crate::t!("macro_rename"),
            text_box(look, us, ed, false, 24.0, ""),
            crate::t!("macro_dlg_ok"),
            Act::RenameOk,
            Act::RenameCancel,
            300.0,
            120.0,
            cx,
        ));
    }
    if let Some(ed) = &d.ai {
        root = root.child(small(
            crate::t!("macro_create_macros_from_desc"),
            text_box(look, us, ed, true, 100.0, crate::t!("macro_ai_placeholder")),
            crate::t!("macro_ai_create"),
            Act::AiOk,
            Act::AiCancel,
            400.0,
            220.0,
            cx,
        ));
    }
    if let Some(m) = &d.msg {
        root = root.child(
            div()
                .absolute()
                .left(px(x0))
                .bottom(px((view.1 - y0 - h).max(0.0) + us * 4.0))
                .w(px(w))
                .px(px(us * 12.0))
                .text_size(px(us * 11.0))
                .text_color(look.danger)
                .child(SharedString::from(m.clone())),
        );
    }
    root.into_any_element()
}

/// The last `n` lines of a text (the pane shows the end of a long output).
fn tail_lines(t: &str, n: usize) -> Vec<String> {
    let v: Vec<&str> = t.lines().collect();
    v[v.len().saturating_sub(n)..].iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first macro and function names of a new dialog, in the language of the run
    fn m1() -> String {
        format!("{} 1", crate::t!("macro_macro"))
    }
    fn stem(n: &str) -> String {
        n.replace(' ', "_")
    }
    fn f1() -> String {
        format!("{}_1", crate::t!("macro_custom_function").replace(' ', "_"))
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("macrodlg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_count_on_from_the_biggest_number() {
        let have = vec!["Macro 1".to_string(), "Macro 4".to_string(), "other".to_string()];
        assert_eq!(next_name(&have, &["Macro", "Macro"], " "), "Macro 5");
        assert_eq!(next_name(&[], &["Macro", "マクロ"], " "), "マクロ 1");
        let have = vec!["Custom_function_2".to_string()];
        assert_eq!(next_name(&have, &["Custom_function", "Custom_function"], "_"), "Custom_function_3");
    }

    #[test]
    fn add_save_rename_copy_delete_write_the_binder() {
        let b = tmp("flow");
        let mut d = MacroDialog::open(true, Some(b.clone()), false);
        assert!(d.items.is_empty());
        d.add(Kind::Macro).unwrap();
        d.add(Kind::Func).unwrap();
        assert_eq!(d.items.len(), 2);
        // Nothing is written before Save
        assert!(!b.join("pyproject.toml").exists());
        d.items[0].edit.ed.insert("# edited\n");
        assert_eq!(d.save_all().unwrap(), 2);
        let toml = std::fs::read_to_string(b.join("pyproject.toml")).unwrap();
        assert!(toml.contains("officework.plugins") && toml.contains("officework.funcs"), "{toml}");
        let text = std::fs::read_to_string(b.join(format!("macros/{}.py", stem(&m1())))).unwrap();
        assert!(text.starts_with("# edited"), "{text}");

        // Open again: rename and copy and delete, then Save
        let mut d = MacroDialog::open(true, Some(b.clone()), false);
        assert_eq!(d.items.len(), 2);
        d.sel = Some(0);
        d.begin_rename();
        d.rename.as_mut().unwrap().insert("Report");
        d.finish_rename();
        assert_eq!(d.items[0].name, "Report");
        d.copy().unwrap();
        assert_eq!(d.items[d.sel.unwrap()].name, "Report_copy");
        d.sel = d.items.iter().position(|i| i.kind == Kind::Func);
        d.delete();
        d.save_all().unwrap();
        let found = entry::discover(Some(&b), &[]);
        let mut names: Vec<String> = found.entries.iter().map(|e| e.name.clone()).collect();
        names.sort();
        assert_eq!(names, vec!["Report".to_string(), "Report_copy".to_string()]);
        assert!(!b.join(format!("macros/{}.py", f1())).exists(), "the file of a deleted function stays");
        assert!(b.join("macros/Report.py").exists());
    }

    #[test]
    fn cancel_leaves_the_binder_alone() {
        let b = tmp("cancel");
        let mut d = MacroDialog::open(false, Some(b.clone()), false);
        d.add(Kind::Macro).unwrap();
        let fx = d.act(Act::Cancel);
        assert_eq!(fx, vec![Eff::Close]);
        assert!(!b.join("pyproject.toml").exists());
    }

    #[test]
    fn without_a_binder_the_add_button_asks_to_save_the_document() {
        let mut d = MacroDialog::open(true, None, false);
        let fx = d.act(Act::Add(Kind::Macro));
        assert!(matches!(&fx[0], Eff::Status(s) if s == crate::t!("macros_save_document_first")), "{fx:?}");
        assert!(d.items.is_empty());
    }

    #[test]
    fn a_broken_pyproject_shows_its_error_and_turns_editing_off() {
        let b = tmp("broken");
        std::fs::write(b.join("pyproject.toml"), "[project\nname = ").unwrap();
        let mut d = MacroDialog::open(true, Some(b), false);
        assert!(d.error.as_deref().is_some_and(|e| e.contains("not valid TOML")));
        assert!(d.code_mut().is_none(), "the code must not be editable");
        assert!(d.act(Act::Add(Kind::Macro)).is_empty());
        assert!(d.items.is_empty());
    }

    #[test]
    fn run_saves_the_selected_macro_first_and_hands_back_its_entry() {
        let b = tmp("run");
        let mut d = MacroDialog::open(true, Some(b.clone()), false);
        d.add(Kind::Macro).unwrap();
        d.items[0].edit.ed.insert("# x\n");
        let fx = d.act(Act::Run);
        match &fx[0] {
            Eff::Run { entry, debug } => {
                assert!(!debug);
                assert_eq!(entry.module, format!("macros.{}", stem(&m1())));
                assert_eq!(entry.attr, "main");
            }
            e => panic!("{e:?}"),
        }
        let text = std::fs::read_to_string(b.join(format!("macros/{}.py", stem(&m1())))).unwrap();
        assert!(text.starts_with("# x"), "the file was not saved before the run: {text}");
        // A second press while it runs does nothing
        assert!(d.act(Act::Run).is_empty());
        d.set_result(true, "hi", "", false);
        assert!(d.out.is_none(), "a good Run shows no pane");
        d.running = true;
        d.set_result(true, "hi", "", true);
        assert_eq!(d.out.as_ref().unwrap().text, "hi");
    }

    #[test]
    fn the_error_line_comes_from_the_traceback_of_the_selected_file() {
        let b = tmp("errline");
        let mut d = MacroDialog::open(true, Some(b), false);
        d.add(Kind::Macro).unwrap();
        d.save_all().unwrap();
        let tb = format!("Traceback (most recent call last):\n  File \"/x/plugin.py\", line 5, in <module>\n  File \"/b/macros/{}.py\", line 7, in main\nZeroDivisionError: x\n", stem(&m1()));
        d.set_result(false, "", &tb, false);
        let o = d.out.as_ref().unwrap();
        assert!(o.failed);
        assert_eq!(o.err_line, Some(6));
    }

    #[test]
    fn a_fence_around_the_answer_is_taken_off() {
        assert_eq!(strip_code_fence("```python\nprint(1)\n```"), "print(1)");
        assert_eq!(strip_code_fence("  print(2)  "), "print(2)");
        assert_eq!(
            strip_code_fence("```python\nfill(\"氏名\", \"x\")\nprint('done')\n```"),
            "fill(\"氏名\", \"x\")\nprint('done')"
        );
    }

    #[test]
    fn an_ai_answer_becomes_a_new_macro_of_the_dialog_or_of_the_binder() {
        let b = tmp("ai");
        let mut d = MacroDialog::open(true, Some(b.clone()), true);
        d.ai_busy = true;
        let msg = finish_ai(Some(&mut d), true, Some(b.clone()), Ok("```python\ndef main():\n    pass\n```".into()));
        assert_eq!(msg, crate::t!("macro_dlg_ai_added"));
        assert!(!d.ai_busy);
        assert_eq!(d.items.len(), 1);
        assert!(d.items[0].edit.ed.text().starts_with("def main"), "the fence is still on");
        assert!(!b.join("pyproject.toml").exists(), "it was written before Save");
        // An error says so and leaves the list as it was
        let msg = finish_ai(Some(&mut d), true, Some(b.clone()), Err("no destination".into()));
        assert!(msg.starts_with("AI:"), "{msg}");
        assert_eq!(d.items.len(), 1);
        // With the dialog gone the macro goes into the binder
        let msg = finish_ai(None, true, Some(b.clone()), Ok("def main():\n    pass\n".into()));
        assert!(msg.contains(".py") || !msg.is_empty(), "{msg}");
        assert_eq!(entry::discover(Some(&b), &[]).entries.len(), 1);
    }

    #[test]
    fn an_error_inside_a_generated_script_maps_to_the_macros_line() {
        let tb = "Traceback (most recent call last):\n  File \"/tmp/x/run.py\", line 105, in <module>\n    y = 1 / 0\nZeroDivisionError: x\n";
        // The macro's first line is line 103 of the script (offset 102): line 105 is its third
        assert_eq!(line_in_script(tb, "run.py", 102, 5), Some(2));
        assert_eq!(line_in_script(tb, "run.py", 200, 5), None, "a line before the macro");
        assert_eq!(line_in_script(tb, "other.py", 102, 5), None);
    }

    #[test]
    fn the_functions_list_belongs_to_calc() {
        let b = tmp("funcs");
        entry::add_entry(&b, entry::FUNCS, "dbl", None).unwrap();
        entry::add_entry(&b, entry::PLUGINS, "m", None).unwrap();
        let c = MacroDialog::open(true, Some(b.clone()), false);
        assert_eq!(c.items.len(), 2);
        let w = MacroDialog::open(false, Some(b), false);
        assert_eq!(w.items.len(), 1, "writer has no functions list");
    }
}
