use crate::{
    document::{Kind, byte},
    style::*,
};
use eframe::egui::{text::LayoutJob, *};
use emerald_core::inline::{Span, Style, spans};
use std::ops::Range;

pub fn typography(k: Kind) -> (FontId, Color32, f32) {
    match k {
        Kind::Heading(n) => {
            let s = match n {
                1 => 29.,
                2 => 23.,
                _ => 20.,
            };
            (bold(s), color::text(), s + 6.)
        }
        Kind::Code => (FontId::monospace(15.5), color::body(), 23.),
        Kind::Task(true) => (font(18.), color::muted(), 26.),
        Kind::Quote => (font(18.), color::body(), 26.),
        _ => (font(18.), color::body(), 26.),
    }
}

#[derive(Default)]
pub struct Inline {
    pub job: LayoutJob,
    links: Vec<(Range<usize>, String)>,
    hidden: Vec<(usize, usize)>,
    len: usize,
}

impl Inline {
    pub fn hit(&self, pos: usize) -> (usize, Option<&str>) {
        let offset = self
            .hidden
            .iter()
            .filter(|(at, _)| *at <= pos)
            .map(|p| p.1)
            .sum::<usize>();
        let link = self
            .links
            .iter()
            .find(|(range, _)| range.contains(&pos))
            .map(|(_, s)| s.as_str());
        (pos + offset, link)
    }
    pub fn contains_link(&self, selection: &Range<usize>) -> bool {
        self.links
            .iter()
            .any(|(link, _)| link.start < selection.end && selection.start < link.end)
    }

    pub fn len(&self) -> usize {
        self.len
    }

    // Each pair describes the opening and closing syntax around one visible run.
    // Keep both delimiters when a selection cuts through a formatted run.
    pub fn slice(&self, raw: &str, range: Range<usize>) -> String {
        let mut result = String::new();
        let mut visible = 0;
        let mut source = 0;
        for pair in self.hidden.as_chunks::<2>().0 {
            let (start, open) = pair[0];
            let (end, close) = pair[1];
            let left = range.start.max(visible);
            let right = range.end.min(start);
            if left < right {
                result.push_str(
                    &raw[byte(raw, source + left - visible)..byte(raw, source + right - visible)],
                );
            }
            source += start - visible;
            let left = range.start.max(start);
            let right = range.end.min(end);
            if left < right {
                let body = source + open;
                let finish = body + end - start;
                result.push_str(&raw[byte(raw, source)..byte(raw, body)]);
                result.push_str(
                    &raw[byte(raw, body + left - start)..byte(raw, body + right - start)],
                );
                result.push_str(&raw[byte(raw, finish)..byte(raw, finish + close)]);
            }
            source += open + end - start + close;
            visible = end;
        }
        let left = range.start.max(visible);
        if left < range.end {
            result.push_str(
                &raw[byte(raw, source + left - visible)..byte(raw, source + range.end - visible)],
            );
        }
        result
    }

    pub fn edited(&self, raw: &str, new: &str, cursor: usize) -> String {
        let old = &self.job.text;
        if old == new {
            return raw.to_owned();
        }
        let start = old
            .chars()
            .zip(new.chars())
            .take(cursor)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take((self.len - start).min(new.chars().count().saturating_sub(cursor)))
            .take_while(|(a, b)| a == b)
            .count();
        let end = self.len - suffix;
        let insert = &new[byte(new, start)..byte(new, new.chars().count() - suffix)];
        for pair in self.hidden.as_chunks::<2>().0 {
            let (a, b) = (pair[0].0, pair[1].0);
            if a <= start
                && end <= b
                && (start != end || (a < start && end < b))
                && !(start == a && end == b && insert.is_empty())
            {
                let base = self.hit(a).0;
                let mut out = raw.to_owned();
                out.replace_range(
                    byte(raw, base + start - a)..byte(raw, base + end - a),
                    insert,
                );
                return out;
            }
        }
        self.slice(raw, 0..start) + insert + &self.slice(raw, end..self.len)
    }

    fn append(&mut self, s: &str, f: &TextFormat) {
        self.job.append(s, 0., f.clone());
        self.len += s.chars().count();
    }
    pub fn layout(kind: Kind, raw: &str, width: f32) -> Self {
        let (font_id, color, h) = typography(kind);
        let mut out = Self::default();
        out.job.wrap.max_width = width;
        let base = TextFormat {
            font_id,
            color,
            line_height: Some(h),
            italics: kind == Kind::Quote,
            strikethrough: if kind == Kind::Task(true) {
                Stroke::new(1.0_f32, color::dim())
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };
        if kind == Kind::Code {
            let code = raw.split_once('\n').map_or("", |x| x.1);
            let body = if code == "```" {
                ""
            } else {
                code.strip_suffix("\n```").unwrap_or(code)
            };
            out.append(body, &base);
            return out;
        }
        out.parse(raw, base);
        out
    }
    pub fn cell(raw: &str, width: f32, header: bool) -> Self {
        let mut out = Self::default();
        out.job.wrap.max_width = width;
        out.parse(
            raw,
            TextFormat {
                font_id: if header { bold(16.) } else { font(16.) },
                color: if header { color::text() } else { color::body() },
                line_height: Some(22.),
                ..Default::default()
            },
        );
        out
    }
    fn parse(&mut self, raw: &str, base: TextFormat) {
        let mut start = 0;
        for Span {
            outer,
            inner,
            style,
        } in spans(raw)
        {
            let mut f = base.clone();
            let mut link = None;
            match style {
                Style::Bold => {
                    f.font_id = bold(f.font_id.size);
                    f.color = color::text()
                }
                Style::Italic => f.italics = true,
                Style::Strike => f.strikethrough = Stroke::new(1.0_f32, color::muted()),
                Style::Code => {
                    f.font_id = FontId::monospace(15.5);
                    f.background = color::shade(0x2a3039, 0xeceff3);
                    f.color = color::shade(0xe1dfed, 0x3f3a5c)
                }
                Style::Link(target) => {
                    f.color = color::mint();
                    f.underline = Stroke::new(1.0_f32, color::shade(0x397963, 0x8cc7b1));
                    link = Some(target);
                }
                Style::Tag(tag) => {
                    f.color = color::lilac();
                    link = Some(tag);
                }
            }
            let label = &raw[inner.clone()];
            self.append(&raw[start..outer.start], &base);
            let opening = raw[outer.start..inner.start].chars().count();
            self.hidden.push((self.len, opening));
            if let Some(target) = link {
                self.links
                    .push((self.len..self.len + label.chars().count(), target));
            }
            self.append(label, &f);
            let closing = raw[inner.end..outer.end].chars().count();
            self.hidden.push((self.len, closing));
            start = outer.end;
        }
        self.append(&raw[start..], &base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_visible_text_preserves_hidden_syntax() {
        let raw = "**Привет** [мир](url) [[Note|雪]]";
        let inline = Inline::layout(Kind::Text, raw, 300.);
        assert_eq!(inline.edited(raw, "Привет мир 雪!", 12), format!("{raw}!"));
        assert_eq!(
            inline.edited(raw, "Привет миры 雪", 11),
            "**Привет** [мир](url)ы [[Note|雪]]"
        );
        assert_eq!(
            inline.edited(raw, "Привет мэр 雪", 9),
            "**Привет** [мэр](url) [[Note|雪]]"
        );
        assert_eq!(inline.slice(raw, 2..9), "**ивет** [ми](url)");
        assert_eq!(inline.edited(raw, "", 0), "");
    }

    #[test]
    fn click_maps_to_source_character() {
        let inline = Inline::layout(Kind::Text, "**Hi** [[Зима|雪]] #tag", 300.);
        assert_eq!(inline.job.text, "Hi 雪 #tag");
        assert_eq!(inline.hit(3), (14, Some("Зима|雪")));
        assert_eq!(inline.hit(5), (18, Some("#tag")));
    }
}
