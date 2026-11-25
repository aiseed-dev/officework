//! The format painter: the button copies the character format at the caret, and the next
//! selection made with the mouse takes it. Esc or pressing the button again drops it.

use crate::*;

/// What the painter carries
#[derive(Clone, Debug)]
pub(crate) struct Painter {
    fmt: kumihan::CharFormat,
    size: Option<f32>,
    font: Option<String>,
}

impl Writer {
    /// The format painter button: copy the format at the caret, or drop the copy
    pub(crate) fn painter_toggle(&mut self) {
        if self.painter.take().is_some() {
            self.status = ui::t!("back_text_editing").into();
            return;
        }
        let sel = self.ed.selection();
        let mut fmt = self.doc.char_format_at(sel.clone());
        // What belongs to the place and not to the look stays where it is
        fmt.field = None;
        fmt.merge = None;
        fmt.ruby = None;
        fmt.footnote = None;
        fmt.sdt = None;
        fmt.link = None;
        self.painter = Some(Painter { fmt, size: self.doc.size_at(sel.clone()), font: self.doc.font_at(sel) });
    }

    /// Gives the copied format to the selection and puts the painter away
    pub(crate) fn painter_apply(&mut self) {
        if !self.ed.has_selection() || self.target != Target::Body {
            return;
        }
        let Some(p) = self.painter.take() else { return };
        self.checkpoint(false);
        let sel = self.ed.selection();
        self.doc.set_body_text(self.ed.text());
        let fmt = p.fmt.clone();
        self.doc.apply_char_format(sel.clone(), move |f| {
            let mut n = fmt.clone();
            n.field = f.field.take();
            n.merge = f.merge.take();
            n.ruby = f.ruby.take();
            n.footnote = f.footnote.take();
            n.sdt = f.sdt.take();
            n.link = f.link.take();
            *f = n;
        });
        match p.size {
            Some(pt) => self.doc.apply_size(sel.clone(), move |_| pt),
            None => self.doc.set_size(sel.clone(), None),
        }
        if let Some(font) = p.font {
            self.doc.apply_font(sel, Some(font));
        }
        self.dirty = true;
        self.relayout_keep();
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[gpui::test]
    fn the_painter_copies_the_format_at_the_caret_to_the_next_selection(cx: &mut gpui::TestAppContext) {
        let w = cx.update(|cx| cx.new(|cx| Writer::new(None, cx)));
        w.update(cx, |this, cx| {
            this.ed = Editor::new("abcdef");
            this.relayout();
            // "abc" bold
            this.ed.move_to(0, false);
            this.ed.move_to(3, true);
            this.run_cmd("bold", cx);
            // copy from inside the bold text
            this.ed.move_to(1, false);
            this.run_cmd("copystyle", cx);
            assert!(this.painter.is_some());
            // select "ef" and let go of the mouse
            this.ed.move_to(4, false);
            this.ed.move_to(6, true);
            this.painter_apply();
            assert!(this.painter.is_none(), "the painter is used once");
            assert!(this.doc.char_format_at(4..6).bold, "ef took the bold");
            assert!(!this.doc.char_format_at(3..4).bold, "d was not touched");
            // Esc drops a copy
            this.ed.move_to(1, false);
            this.run_cmd("copystyle", cx);
            this.cancel_now(cx);
            assert!(this.painter.is_none());
        });
    }
}
