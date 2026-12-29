pub use emerald_core::block::*;
use std::{
    collections::BTreeSet,
    ops::Range,
    time::{Duration, Instant},
};

pub const TYPES: &[(&str, &str, &str)] = &[
    ("Text", "", "T"),
    ("Heading 1", "# ", "H1"),
    ("Heading 2", "## ", "H2"),
    ("Heading 3", "### ", "H3"),
    ("To-do list", "- [ ] ", "☑"),
    ("Table", "table", "table"),
    ("Image", "![", "image"),
    ("Bulleted list", "- ", "•"),
    ("Numbered list", "1. ", "1."),
    ("Quote", "> ", "“"),
    ("Code block", "```", "<>"),
    ("Divider", "---", "—"),
];

pub fn byte(s: &str, char_pos: usize) -> usize {
    s.char_indices().nth(char_pos).map_or(s.len(), |(n, _)| n)
}

/// Block index and character offset, or the row-major cell index in a table.
#[derive(Clone, Copy, Debug, Default)]
pub struct Caret(pub usize, pub usize);

struct Change {
    range: Range<usize>,
    blocks: Vec<Block>,
    cursor: Caret,
}

pub struct Document {
    pub blocks: Vec<Block>,
    pub crlf: bool,
    pub properties: crate::properties::Properties,
    undo: Vec<Change>,
    redo: Vec<Change>,
    typing: Option<(usize, Instant)>,
}

impl Document {
    // Keep absolute indices so scoped edits use the same history and Markdown.
    pub fn subtree(&self, root: usize) -> Range<usize> {
        let block = &self.blocks[root];
        let mut end = root + 1;
        match block.kind() {
            Kind::Heading(level) => {
                while end < self.blocks.len()
                    && !matches!(self.blocks[end].kind(), Kind::Heading(n) if n <= level)
                {
                    end += 1;
                }
            }
            _ => {
                let depth = block.indent().len();
                for (i, b) in self.blocks.iter().enumerate().skip(end) {
                    if b.indent().len() > depth {
                        end = i + 1;
                    } else if !b.text.is_empty() || !b.prefix.trim().is_empty() {
                        break;
                    }
                }
            }
        }
        root..end
    }

    pub fn block_at_line(&self, mut line: usize) -> Option<usize> {
        line = line.checked_sub(self.properties.lines())?;
        self.blocks.iter().position(|b| {
            let lines = 1 + b.text.matches('\n').count();
            if line < lines {
                return true;
            }
            line -= lines;
            false
        })
    }

    pub fn anchor(&self, fragment: &str) -> Option<usize> {
        if let Some(id) = fragment.strip_prefix('^') {
            self.blocks
                .iter()
                .position(|b| b.reference().is_some_and(|(_, key)| key == id))
        } else {
            let heading = fragment.replace("%20", " ").to_lowercase();
            self.blocks.iter().position(|b| {
                matches!(b.kind(), Kind::Heading(_)) && b.label().to_lowercase() == heading
            })
        }
    }

    pub fn fold_end(&self, i: usize) -> usize {
        let block = &self.blocks[i];
        if block.text.is_empty() && block.prefix.trim().is_empty() {
            return i + 1;
        }
        let end = self.subtree(i).end;
        // A trailing newline alone doesn't make a heading expandable.
        if self.blocks[i + 1..end]
            .iter()
            .any(|b| !b.text.is_empty() || !b.prefix.trim().is_empty())
        {
            end
        } else {
            i + 1
        }
    }

    pub fn folds(&self) -> Vec<(usize, u64)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(i, b)| b.folded && self.fold_end(*i) > i + 1)
            .map(|(i, b)| (i, b.fold_key()))
            .collect()
    }

    pub fn restore_folds(&mut self, folds: &[(usize, u64)]) {
        if folds.is_empty() {
            return;
        }
        // Source edits can shift lines. Match the nearest identical parent and
        // never hide an unrelated section just because it took the same index.
        let wanted: BTreeSet<_> = folds.iter().map(|&(_, key)| key).collect();
        let mut parents: BTreeSet<_> = self
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (b.fold_key(), i))
            .filter(|(key, i)| wanted.contains(key) && self.fold_end(*i) > i + 1)
            .collect();
        for &(at, key) in folds {
            let before = parents.range((key, 0)..(key, at)).next_back();
            let after = parents.range((key, at)..=(key, usize::MAX)).next();
            if let Some(&(_, i)) = after
                .into_iter()
                .chain(before)
                .min_by_key(|(_, i)| i.abs_diff(at))
            {
                parents.remove(&(key, i));
                self.blocks[i].folded = true;
            }
        }
    }

    pub fn reference_block(&mut self, i: usize) -> String {
        let mut b = self.blocks[i].clone();
        if let Some((_, id)) = b.reference() {
            return id.to_owned();
        }
        let mut n = chrono::Utc::now().timestamp_micros() as u32;
        while self.anchor(&format!("^{n:08x}")).is_some() {
            n = n.wrapping_add(1);
        }
        let id = format!("{n:08x}");
        b.text.push_str(&format!(" ^{id}"));
        self.change(i..i + 1, vec![b], Caret(i, 0));
        id
    }
    pub fn new(s: &str) -> Self {
        let crlf = s.contains("\r\n") && s.matches('\n').count() == s.matches("\r\n").count();
        let (properties, s) = crate::properties::Properties::split(s);
        let blocks = if crlf {
            parse(&s.replace("\r\n", "\n"))
        } else {
            parse(s)
        };
        Self {
            blocks,
            properties,
            crlf,
            undo: vec![],
            redo: vec![],
            typing: None,
        }
    }
    pub fn word_count(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| {
                if let Some(table) = &b.table {
                    table
                        .rows
                        .iter()
                        .flatten()
                        .map(|v| v.split_whitespace().count())
                        .sum()
                } else {
                    b.prefix.split_whitespace().count() + b.text.split_whitespace().count()
                }
            })
            .sum()
    }
    pub fn markdown(&self) -> String {
        let mut s = String::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if i > 0 {
                s.push('\n')
            }
            s.push_str(&b.prefix);
            s.push_str(&b.text);
        }
        if self.crlf {
            s = s.replace('\n', "\r\n");
        }
        self.properties.join(&s, self.crlf)
    }
    fn apply(&mut self, change: Change, cursor: Caret) -> Change {
        let start = change.range.start;
        let range = start..start + change.blocks.len();
        let blocks = self.blocks.splice(change.range, change.blocks).collect();
        Change {
            range,
            blocks,
            cursor,
        }
    }
    pub fn undo(&mut self, redo: bool, cursor: Caret) -> Option<Caret> {
        self.typing = None;
        let change = (if redo { &mut self.redo } else { &mut self.undo }).pop()?;
        let pos = change.cursor;
        let reverse = self.apply(change, cursor);
        (if redo { &mut self.undo } else { &mut self.redo }).push(reverse);
        Some(pos)
    }
    pub fn change(&mut self, range: Range<usize>, blocks: Vec<Block>, cursor: Caret) {
        self.typing = None;
        let prev = self.apply(
            Change {
                range,
                blocks,
                cursor,
            },
            cursor,
        );
        self.redo.clear();
        if self.undo.len() >= 256 {
            self.undo.remove(0);
        }
        self.undo.push(prev);
    }
    pub fn end_typing(&mut self) {
        self.typing = None;
    }
    pub fn edit(&mut self, i: usize, block: Block, pos: usize) {
        if self
            .typing
            .is_some_and(|(last, t)| i == last && t.elapsed() < Duration::from_millis(650))
        {
            self.blocks[i] = block;
        } else {
            self.change(i..i + 1, vec![block], Caret(i, pos));
        }
        self.typing = Some((i, Instant::now()));
    }
    pub fn split(
        &mut self,
        i: usize,
        selected: Range<usize>,
        child_indent: Option<String>,
    ) -> Caret {
        let mut b = self.blocks[i].clone();
        let cursor = Caret(i, selected.start);
        let inline = crate::inline::Inline::layout(b.kind(), b.label(), f32::INFINITY);
        let right = inline.slice(b.label(), selected.end..inline.len());
        b.text = inline.slice(b.label(), 0..selected.start) + &b.text[b.label().len()..];
        if child_indent.is_none() && b.text.is_empty() && right.is_empty() && !b.prefix.is_empty() {
            self.change(i..i + 1, vec![Block::default()], cursor);
            return Caret(i, 0);
        }
        let next = Block {
            prefix: child_indent.unwrap_or_else(|| b.next_prefix()),
            text: right,
            table: None,
            folded: false,
        };
        self.change(i..i + 1, vec![b, next], cursor);
        Caret(i + 1, 0)
    }
    pub fn merge(&mut self, i: usize) -> Caret {
        let mut b = self.blocks[i - 1].clone();
        // A paragraph at the edge of a grid must never become part of its last cell.
        if matches!(
            b.kind(),
            Kind::Table | Kind::Live | Kind::Image | Kind::Divider | Kind::Code
        ) {
            if self.blocks[i] == Block::default() {
                self.change(i..i + 1, vec![], Caret(i, 0));
            }
            return Caret(i - 1, b.text.chars().count());
        }
        if matches!(
            self.blocks[i].kind(),
            Kind::Table | Kind::Live | Kind::Image | Kind::Divider | Kind::Code
        ) && b != Block::default()
        {
            return Caret(i, 0);
        }
        let pos = crate::inline::Inline::layout(b.kind(), b.label(), f32::INFINITY).len();
        if b.text.is_empty() && b.prefix.is_empty() {
            b = self.blocks[i].clone();
        } else {
            b.text.push_str(&self.blocks[i].text);
        }
        self.change(i - 1..i + 1, vec![b], Caret(i, 0));
        Caret(i - 1, pos)
    }
    pub fn move_range(&mut self, from: Range<usize>, to: usize) {
        let i = from.start;
        if i == to {
            return;
        }
        let range = i.min(to)..i.max(to) + from.len();
        let mut items = self.blocks[range.clone()].to_vec();
        if i < to {
            items.rotate_left(from.len())
        } else {
            items.rotate_right(from.len())
        }
        self.change(range, items, Caret(i, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_roundtrip() {
        for s in [
            "",
            "one\n\n  - [X] text\n> abc  \n  ",
            "## C\r\n\r\n1. title\r\n",
            "```rs\n# foo\n\n```\n---\n",
            "## Привет 📝\n- [[foo]]\n\n",
            "a\r\nb\n",
        ] {
            assert_eq!(Document::new(s).markdown(), s);
        }
    }
    #[test]
    fn unicode_history() {
        let mut d = Document::new("- [x] Зима☃️\n- last");
        d.split(0, 4..4, None);
        assert_eq!(d.markdown(), "- [x] Зима\n- [ ] ☃️\n- last");
        d.move_range(1..2, 2);
        assert_eq!(d.markdown(), "- [x] Зима\n- last\n- [ ] ☃️");
        d.undo(false, Caret(1, 0));
        d.undo(false, Caret(1, 0));
        assert_eq!(d.markdown(), "- [x] Зима☃️\n- last");
        d.undo(true, Caret(0, 4));
        d.merge(1);
        assert_eq!(d.markdown(), "- [x] Зима☃️\n- last");
    }
}
