//! Tracked changes (`text:tracked-changes`, ODF 1.3, 5.5).

use kumihan::Paragraph;

use super::W;

/// The changes found while the body is written
#[derive(Default)]
pub(crate) struct Tracked {}

impl W<'_> {
    /// `text:tracked-changes`, which stands first in the text
    pub(crate) fn tracked_changes_xml(&mut self) -> String {
        String::new()
    }

    /// What goes around the content of a paragraph for its changes
    pub(crate) fn change_wrap(&mut self, _p: &Paragraph) -> (String, String) {
        (String::new(), String::new())
    }

    /// The marks of the changes inside a paragraph
    pub(crate) fn change_events(&mut self, _p: &Paragraph) -> Vec<(usize, String)> {
        Vec::new()
    }
}
