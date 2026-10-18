//! **The document as a part of another program's window** (the Flet control
//! `OfficeworkDoc`; docs/sekkei/flet-client.ja.adoc, "表計算と文書の部品",
//! 2026-10-18).
//!
//! In this form the view draws only the pages: no title bar, ribbon, tabs,
//! side panels or status bar, and it takes its size from the room its
//! parent gives it. Typing, selecting, the IME, copy and paste and undo work
//! as in the application. The program that owns the window is told that the
//! document changed about a second after typing stops ([`Writer::part_poll`])
//! and reads and writes the text as AsciiDoc ([`Writer::part_get_adoc`],
//! [`Writer::part_set_adoc`]).
//!
//! The standalone writer and the integrated application never set this up,
//! so they are as they were.

use crate::*;

/// How long typing must stay quiet before the program is told
const QUIET: std::time::Duration = std::time::Duration::from_millis(1000);

/// What `OfficeworkDoc` sets on the view
#[derive(Clone, Debug)]
pub struct PartOptions {
    /// Typing and every other change from the keyboard and the mouse is refused
    pub read_only: bool,
    /// True: sheets of paper one above the other. False: one continuous page.
    pub pages: bool,
}

impl Default for PartOptions {
    fn default() -> Self {
        PartOptions { read_only: false, pages: true }
    }
}

/// The view's state as a part
pub(crate) struct Part {
    pub(crate) read_only: bool,
    pub(crate) pages: bool,
    /// `layout_gen` when the document was last reported or rebased
    gen_seen: u64,
    /// When the layout last changed after that, while it waits to be reported
    changed_at: Option<std::time::Instant>,
    /// A hash of the document as the program last heard of it
    hash: u64,
}

fn hash_of(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl Writer {
    /// Turns the view into a part. Call once, right after [`Writer::new`].
    pub fn enter_part(&mut self) {
        // Opening a file is the owner's business, and an .adoc is shown as its
        // pages, not as its text beside them
        self.embedded = true;
        self.code_open = false;
        // The rulers are an application's chrome
        self.ruler = false;
        self.part = Some(Part { read_only: false, pages: true, gen_seen: 0, changed_at: None, hash: 0 });
        self.part_rebase();
    }

    /// Applies the control's properties
    pub fn part_options(&mut self, o: &PartOptions) {
        let Some(p) = self.part.as_mut() else { return };
        let was = p.pages;
        p.read_only = o.read_only;
        p.pages = o.pages;
        if was != o.pages {
            // The pages are laid out again for the other form
            self.lay();
        }
    }

    /// Opens the file the control names (None: an empty document). Returns
    /// what went wrong, if anything.
    pub fn part_open(&mut self, path: Option<&std::path::Path>) -> Result<(), String> {
        match path {
            Some(p) => {
                if !p.is_file() {
                    return Err(format!("{} が開けません", p.display()));
                }
                let opened = self.opened;
                self.dirty = false;
                self.open(p.to_path_buf());
                if self.opened == opened {
                    return Err(self.status.to_string());
                }
            }
            None => {
                self.set_doc(Document::default());
                self.path = None;
                self.dirty = false;
                self.native = true;
            }
        }
        self.part_rebase();
        Ok(())
    }

    /// The view is read only
    pub(crate) fn part_ro(&self) -> bool {
        self.part.as_ref().is_some_and(|p| p.read_only)
    }

    /// The document as AsciiDoc
    pub fn part_get_adoc(&mut self) -> String {
        self.flush_target();
        kumihan::adoc::write(&self.doc)
    }

    /// Replaces the document with this AsciiDoc text. One undo step.
    pub fn part_set_adoc(&mut self, text: &str) -> Result<(), String> {
        let (doc, notes) = kumihan::adoc::parse_full(&text.replace("\r\n", "\n"))?;
        self.acted = false;
        self.checkpoint(false);
        self.target = Target::Body;
        self.hf_edit = None;
        self.notes = notes.iter().map(|n| SharedString::from(n.clone())).collect();
        self.set_doc(doc);
        self.render_formulas();
        self.dirty = true;
        self.part_rebase();
        Ok(())
    }

    /// Saves to `path`, or to the file that was opened. Returns the path.
    pub fn part_save(&mut self, path: Option<&std::path::Path>) -> Result<PathBuf, String> {
        let p = path
            .map(|p| p.to_path_buf())
            .or_else(|| self.path.clone())
            .ok_or_else(|| "保存先がありません(path を渡してください)".to_string())?;
        self.save_to(p.clone());
        if self.dirty {
            return Err(self.status.to_string());
        }
        Ok(p)
    }

    /// Takes the document as it is now as the state the program knows
    pub fn part_rebase(&mut self) {
        let hash = hash_of(&kumihan::adoc::write(&self.doc));
        let gen = self.layout_gen;
        if let Some(p) = self.part.as_mut() {
            p.hash = hash;
            p.gen_seen = gen;
            p.changed_at = None;
        }
    }

    /// True once, about a second after the document stopped changing, when
    /// what it holds differs from what the program last heard of. Cheap
    /// while nothing changes: call it often.
    pub fn part_poll(&mut self) -> bool {
        let gen = self.layout_gen;
        let Some(p) = self.part.as_mut() else { return false };
        if gen != p.gen_seen {
            p.gen_seen = gen;
            p.changed_at = Some(std::time::Instant::now());
            return false;
        }
        let Some(at) = p.changed_at else { return false };
        if at.elapsed() < QUIET {
            return false;
        }
        p.changed_at = None;
        // Typing may be inside a table cell: bring it into the document first
        self.flush_target();
        let hash = hash_of(&kumihan::adoc::write(&self.doc));
        let p = self.part.as_mut().expect("a part");
        if hash == p.hash {
            return false;
        }
        p.hash = hash;
        true
    }

    /// Whether a report is waiting for the quiet second (the owner keeps
    /// polling while it is)
    pub fn part_pending(&self) -> bool {
        self.part.as_ref().is_some_and(|p| p.changed_at.is_some())
    }

    /// Sets the size the view takes in place of the window's: the pane the
    /// pages are drawn in, as it was last laid out
    pub(crate) fn part_size(&mut self, window: &Window) {
        let (_, _, w, h) = self.pane_box.get();
        let (w, h) = if w > 0.0 && h > 0.0 {
            (w, h)
        } else {
            (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height))
        };
        self.view_h_px = h.max(100.0);
        // The page is shrunk to fit the width, never enlarged
        let paper = self.pg.w_mm * PX_PER_MM;
        if paper > 0.0 {
            self.zoom = ((w - 56.0) / paper).clamp(0.2, 1.0);
        }
        self.view_w_px = w.max(200.0);
    }

    /// Release the file lock the application would hold
    pub fn part_close(&mut self) {
        self.release_lock();
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    fn part(cx: &mut gpui::TestAppContext) -> gpui::Entity<Writer> {
        let w = cx.update(|cx| cx.new(|cx| Writer::new(None, cx)));
        w.update(cx, |this, _| this.enter_part());
        w
    }

    /// AsciiDoc goes in as one undo step and comes out as it was written
    #[gpui::test]
    fn the_text_goes_in_and_out_as_asciidoc(cx: &mut gpui::TestAppContext) {
        let w = part(cx);
        w.update(cx, |this, _| {
            let before = this.part_get_adoc();
            let src = "= 題\n\n== 見出し\n\n本文です。\n\n* 一\n* 二\n";
            this.part_set_adoc(src).unwrap();
            assert_eq!(this.part_get_adoc(), src);
            assert_eq!(this.undo_stack.len(), 1, "one undo step");
            this.undo_step();
            assert_eq!(this.part_get_adoc(), before, "undo does not bring back the document before");
        });
    }

    /// A change is reported once, about a second after the last one, and the
    /// program's own set_adoc is not reported
    #[gpui::test]
    fn a_change_is_reported_after_a_quiet_second(cx: &mut gpui::TestAppContext) {
        let w = part(cx);
        w.update(cx, |this, _| {
            this.part_set_adoc("= 題\n\n本文\n").unwrap();
            assert!(!this.part_poll(), "the program's own write was reported");
            // The person types
            this.doc = Document::plain("本文に足した");
            this.ed = Editor::new(&this.doc.body_text());
            this.relayout();
            assert!(!this.part_poll(), "reported at once");
            assert!(this.part_pending(), "not waiting for the quiet second");
            std::thread::sleep(std::time::Duration::from_millis(1100));
            assert!(this.part_poll(), "not reported after the quiet second");
            assert!(!this.part_poll(), "reported twice");
            // A layout that changes nothing in the text is not a change
            this.relayout();
            std::thread::sleep(std::time::Duration::from_millis(1100));
            assert!(!this.part_poll(), "an unchanged document was reported");
        });
    }

    /// A read-only part refuses typing; the program may still set the text
    #[gpui::test]
    fn a_read_only_part_refuses_typing(cx: &mut gpui::TestAppContext) {
        let w = part(cx);
        w.update(cx, |this, _| {
            this.part_options(&PartOptions { read_only: true, pages: true });
            assert!(this.typing_blocked(false), "typing is not blocked");
            this.part_set_adoc("= 題\n\n本文\n").unwrap();
            assert!(this.part_get_adoc().contains("本文"));
        });
    }

    /// An empty `src` is an empty document; a missing file is an error
    #[gpui::test]
    fn opening_a_missing_file_is_an_error(cx: &mut gpui::TestAppContext) {
        let w = part(cx);
        w.update(cx, |this, _| {
            assert!(this.part_open(Some(std::path::Path::new("/nonexistent/x.adoc"))).is_err());
            assert!(this.part_open(None).is_ok());
            assert_eq!(this.part_get_adoc().trim(), "");
        });
    }
}
