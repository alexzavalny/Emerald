use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Style {
    Bold,
    Italic,
    Strike,
    Code,
    /// The target as written: a note, a web address or a file.
    Link(String),
    Tag(String),
}

/// A styled run in a block. The bytes of `outer` outside `inner` are Markdown syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
    pub style: Style,
}

pub fn spans(raw: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut skip = 0;
    for (i, c) in raw.char_indices() {
        if i < skip || !matches!(c, '[' | '*' | '`' | '#' | '~') {
            continue;
        }
        let tail = &raw[i..];
        // Offsets of the visible text, and the length of the whole run.
        let (inner, used, style) = if let Some(stripped) = tail.strip_prefix("[[")
            && let Some((inside, _)) = stripped.split_once("]]")
        {
            let label = inside.split_once('|').map_or(inside, |(_, l)| l);
            let end = inside.len() + 2;
            (
                end - label.len()..end,
                end + 2,
                Style::Link(inside.to_owned()),
            )
        } else if let Some(stripped) = tail.strip_prefix('[')
            && let Some((label, rest)) = stripped.split_once("](")
            && let Some((target, _)) = rest.split_once(')')
        {
            (
                1..1 + label.len(),
                label.len() + 4 + target.len(),
                Style::Link(target.to_owned()),
            )
        } else if c == '#' && (i == 0 || raw[..i].ends_with(char::is_whitespace)) {
            let tag = tail
                .split(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '-' | '_' | '/' | '#')))
                .next()
                .unwrap();
            if tag.len() < 2 {
                continue;
            }
            (0..tag.len(), tag.len(), Style::Tag(tag.to_owned()))
        } else {
            let (marker, style) = if tail.starts_with("**") {
                ("**", Style::Bold)
            } else if tail.starts_with("~~") {
                ("~~", Style::Strike)
            } else if c == '`' {
                ("`", Style::Code)
            } else if c == '*' {
                ("*", Style::Italic)
            } else {
                continue;
            };
            let Some((inside, _)) = tail[marker.len()..].split_once(marker) else {
                continue;
            };
            if inside.is_empty() {
                continue;
            }
            let end = marker.len() + inside.len();
            (marker.len()..end, end + marker.len(), style)
        };
        out.push(Span {
            outer: i..i + used,
            inner: i + inner.start..i + inner.end,
            style,
        });
        skip = i + used;
    }
    out
}
