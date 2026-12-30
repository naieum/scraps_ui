//! Shared editor model for input, multiline text and code. All offsets are UTF-8 byte offsets.
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
mod field;
pub mod minimap;
pub use field::{Diagnostic, Editor, EditorSession, EditorViewport, Mode, highlight};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub caret: usize,
}
impl Selection {
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn is_empty(self) -> bool {
        self.anchor == self.caret
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorPosition {
    pub offset: usize,
    pub line: usize,
    pub column: usize,
    pub line_index: usize,
    pub column_bytes: usize,
    pub selection: Selection,
}
impl Default for CursorPosition {
    fn default() -> Self {
        Self {
            offset: 0,
            line: 1,
            column: 1,
            line_index: 0,
            column_bytes: 0,
            selection: Selection::default(),
        }
    }
}
impl std::fmt::Display for CursorPosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ln {}, Col {}", self.line, self.column)
    }
}

#[derive(Clone, Debug)]
struct Edit {
    start: usize,
    removed: String,
    inserted: String,
    before: Selection,
    after: Selection,
}
impl Edit {
    fn size(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}
#[derive(Clone, Debug, Default)]
pub struct EditBuffer {
    text: String,
    selection: Selection,
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    bytes: usize,
    revision: u64,
}
fn boundary(s: &str, i: usize) -> usize {
    s.floor_char_boundary(i.min(s.len()))
}
impl EditBuffer {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn selection(&self) -> Selection {
        self.selection
    }
    pub fn selected(&self) -> &str {
        &self.text[self.selection.range()]
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn set_text(&mut self, text: impl Into<String>) {
        let old = self.selection;
        let rev = self.revision;
        *self = Self::new(text);
        self.select(old.anchor, old.caret);
        self.revision = rev + 1;
    }
    pub fn select(&mut self, anchor: usize, caret: usize) {
        self.selection = Selection {
            anchor: boundary(&self.text, anchor),
            caret: boundary(&self.text, caret),
        };
    }
    pub fn select_all(&mut self) {
        self.select(0, self.text.len());
    }
    pub fn move_to(&mut self, to: usize, extend: bool) {
        self.select(if extend { self.selection.anchor } else { to }, to);
    }
    pub fn cursor(&self) -> CursorPosition {
        let offset = self.selection.caret;
        let prefix = &self.text[..offset];
        let line_index = prefix.bytes().filter(|&v| v == b'\n').count();
        let line = &prefix[prefix.rfind('\n').map_or(0, |i| i + 1)..];
        CursorPosition {
            offset,
            line: line_index + 1,
            column: line.chars().count() + 1,
            line_index,
            column_bytes: line.len(),
            selection: self.selection,
        }
    }
    pub fn line(&self) -> Range<usize> {
        let i = self.selection.caret;
        self.text[..i].rfind('\n').map_or(0, |v| v + 1)
            ..self.text[i..].find('\n').map_or(self.text.len(), |v| i + v)
    }
    pub fn select_word(&mut self, index: usize) {
        let i = boundary(&self.text, index);
        if let Some((start, word)) = self
            .text
            .split_word_bound_indices()
            .find(|(a, s)| i >= *a && i < *a + s.len())
        {
            self.select(start, start + word.len());
        }
    }
    pub fn adjacent(&self, right: bool, word: bool) -> usize {
        let p = self.selection.caret;
        if right {
            let s = &self.text[p..];
            if word {
                return p + s
                    .unicode_word_indices()
                    .next()
                    .map_or(s.len(), |(i, w)| i + w.len());
            }
            p + s.graphemes(true).next().map_or(0, str::len)
        } else {
            let s = &self.text[..p];
            if word {
                return s.unicode_word_indices().next_back().map_or(0, |(i, _)| i);
            }
            s.grapheme_indices(true).next_back().map_or(0, |(i, _)| i)
        }
    }
    pub fn replace(&mut self, s: &str) {
        let r = self.selection.range();
        self.edit(r, s, self.selection.range().start + s.len());
    }
    fn edit(&mut self, range: Range<usize>, s: &str, caret: usize) {
        if self.text[range.clone()] == *s {
            self.move_to(caret, false);
            return;
        }
        let before = self.selection;
        let removed = self.text[range.clone()].to_string();
        self.text.replace_range(range.clone(), s);
        self.move_to(caret, false);
        let op = Edit {
            start: range.start,
            removed,
            inserted: s.to_owned(),
            before,
            after: self.selection,
        };
        self.redo.clear();
        self.bytes += op.size();
        self.undo.push_back(op);
        while self.undo.len() > 2048 || self.bytes > 8 * 1024 * 1024 {
            if let Some(e) = self.undo.pop_front() {
                self.bytes -= e.size();
            } else {
                break;
            }
        }
        self.revision += 1;
    }
    pub fn insert(&mut self, s: &str, auto_pair: bool) {
        if auto_pair && s.len() == 1 {
            let c = s.as_bytes()[0] as char;
            let range = self.selection.range();
            if self.selection.is_empty()
                && ")]}\"'".contains(c)
                && self.text[range.start..].starts_with(c)
            {
                self.move_to(range.start + 1, false);
                return;
            }
            let end = match c {
                '(' => Some(')'),
                '{' => Some('}'),
                '[' => Some(']'),
                '"' | '\'' => Some(c),
                _ => None,
            };
            if let Some(end) = end {
                let v = format!("{c}{}{end}", self.selected());
                let caret = range.start + v.len() - 1;
                self.edit(range, &v, caret);
                return;
            }
        }
        self.replace(s);
    }
    pub fn newline(&mut self, indent: bool) {
        if !indent {
            self.replace("\n");
            return;
        }
        let prefix = &self.text[self.line().start..self.selection.caret];
        let spaces = &prefix[..prefix.len() - prefix.trim_start_matches([' ', '\t']).len()];
        let more = if prefix.trim_end().ends_with(['{', '(', '[']) {
            "    "
        } else {
            ""
        };
        self.replace(&format!("\n{spaces}{more}"));
    }
    pub fn delete(&mut self, forward: bool, word: bool, pairs: bool) {
        let mut range = self.selection.range();
        if range.is_empty() {
            let adjacent = self.adjacent(forward, word);
            if forward {
                range.end = adjacent;
            } else {
                range.start = adjacent;
            }
            if pairs
                && !forward
                && !word
                && range.end < self.text.len()
                && matches!(
                    self.text.as_bytes().get(range.start..=range.end),
                    Some(b"()" | b"[]" | b"{}" | b"\"\"" | b"''")
                )
            {
                range.end += 1;
            }
        }
        let start = range.start;
        self.edit(range, "", start);
    }
    /// Delete a scalar range relative to the caret. Backends use characters,
    /// while selections and the undo history use UTF-8 byte offsets.
    pub fn delete_surrounding(&mut self, relative: i32, count: u32) {
        let caret = self.selection.caret;
        let column = self.text[..caret]
            .chars()
            .count()
            .saturating_add_signed(relative as isize);
        let start = self
            .text
            .char_indices()
            .nth(column)
            .map_or(self.text.len(), |(i, _)| i);
        let end = start
            + self.text[start..]
                .char_indices()
                .nth(count as usize)
                .map_or(self.text.len() - start, |(i, _)| i);
        if start == end {
            return;
        }
        let next = caret.saturating_sub(caret.min(end).saturating_sub(start));
        self.edit(start..end, "", next);
    }
    /// Indent or outdent the selected logical lines as one undo transaction.
    pub fn indent(&mut self, outdent: bool, columns: usize) {
        let cols = columns.clamp(1, 16);
        let selected = self.selection;
        let range = selected.range();
        if range.is_empty() && !outdent {
            self.replace(&" ".repeat(cols));
            return;
        }
        let start = self.text[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let end = if !range.is_empty() && self.text[..range.end].ends_with('\n') {
            range.end
        } else {
            self.text[range.end..]
                .find('\n')
                .map_or(self.text.len(), |i| range.end + i)
        };
        let mut output = String::new();
        let mut pos = start;
        let mut updated = selected;
        for line in self.text[start..end].split_inclusive('\n') {
            let remove = if !outdent {
                0
            } else if line.starts_with('\t') {
                1
            } else {
                line.bytes().take(cols).take_while(|c| *c == b' ').count()
            };
            for (from, to) in [
                (selected.anchor, &mut updated.anchor),
                (selected.caret, &mut updated.caret),
            ] {
                if from >= pos && from <= pos + line.len() {
                    *to = start
                        + output.len()
                        + if outdent {
                            (from - pos).saturating_sub(remove)
                        } else {
                            from - pos + cols
                        };
                }
            }
            if !outdent {
                output.push_str(&" ".repeat(cols));
            }
            output.push_str(&line[remove..]);
            pos += line.len();
        }
        if self.text[start..end] == output {
            return;
        }
        self.edit(start..end, &output, updated.caret);
        self.select(updated.anchor, updated.caret);
        if let Some(last) = self.undo.back_mut() {
            last.after = self.selection;
        }
    }
    pub fn undo(&mut self) -> bool {
        let Some(op) = self.undo.pop_back() else {
            return false;
        };
        self.bytes -= op.size();
        self.text
            .replace_range(op.start..op.start + op.inserted.len(), &op.removed);
        self.selection = op.before;
        self.redo.push(op);
        self.revision += 1;
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(op) = self.redo.pop() else {
            return false;
        };
        self.bytes += op.size();
        self.text
            .replace_range(op.start..op.start + op.removed.len(), &op.inserted);
        self.selection = op.after;
        self.undo.push_back(op);
        self.revision += 1;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_clusters_and_pairs() {
        let mut e = EditBuffer::new("é\n🧑‍💻a\u{301}");
        e.move_to(usize::MAX, false);
        assert_eq!(e.cursor().line, 2);
        e.delete(false, false, false);
        e.delete(false, false, false);
        assert_eq!(e.text(), "é\n");
        assert!(e.undo());
        assert_eq!(e.text(), "é\n🧑‍💻");
        assert!(e.redo());
        e.insert("{", true);
        assert_eq!(e.text(), "é\n{}");
        e.delete(false, false, true);
        assert_eq!(e.text(), "é\n");
        e.select(1, usize::MAX);
        assert_eq!(e.selected(), "é\n");
        e.replace("one");
        e.undo();
        assert_eq!(e.selected(), "é\n");
    }
}
