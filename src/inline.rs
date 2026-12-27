use crate::{document::Kind, style::*};
use eframe::egui::{text::LayoutJob, *};
use std::ops::Range;

pub fn typography(k: Kind) -> (FontId, Color32, f32) {
    match k {
        Kind::Heading(n) => {
            let s = match n {
                1 => 29.,
                2 => 23.,
                _ => 20.,
            };
            (bold(s), TEXT, s + 6.)
        }
        Kind::Code => (FontId::monospace(15.5), BODY, 23.),
        Kind::Task(true) => (font(18.), MUTED, 26.),
        Kind::Quote => (font(18.), BODY, 26.),
        _ => (font(18.), BODY, 26.),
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
                Stroke::new(1.0_f32, DIM)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };
        if kind == Kind::Code {
            let code = raw
                .strip_prefix("```")
                .and_then(|s| s.split_once('\n'))
                .map_or(raw, |x| x.1);
            out.append(code.strip_suffix("\n```").unwrap_or(code), &base);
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
                color: if header { TEXT } else { BODY },
                line_height: Some(22.),
                ..Default::default()
            },
        );
        out
    }
    fn parse(&mut self, raw: &str, base: TextFormat) {
        let out = self;
        let mut start = 0;
        let mut skip = 0;
        for (i, c) in raw.char_indices() {
            if i < skip || !matches!(c, '[' | '*' | '`' | '#' | '~') {
                continue;
            }
            let tail = &raw[i..];
            let mut f = base.clone();
            let mut link = None;
            let (n, label, used) = if let Some(stripped) = tail.strip_prefix("[[")
                && let Some((inside, _)) = stripped.split_once("]]")
            {
                let label = inside.split_once('|').map_or(inside, |(_, l)| l);
                link = Some(inside.to_owned());
                (inside.len() + 2 - label.len(), label, inside.len() + 4)
            } else if let Some(stripped) = tail.strip_prefix('[')
                && let Some((label, rest)) = stripped.split_once("](")
                && let Some((target, _)) = rest.split_once(')')
            {
                link = Some(target.to_owned());
                (1, label, label.len() + 4 + target.len())
            } else if c == '#' && (i == 0 || raw[..i].ends_with(char::is_whitespace)) {
                let tag = tail
                    .split(|ch: char| {
                        !(ch.is_alphanumeric() || matches!(ch, '-' | '_' | '/' | '#'))
                    })
                    .next()
                    .unwrap();
                if tag.len() < 2 {
                    continue;
                }
                link = Some(tag.to_owned());
                (0, tag, tag.len())
            } else {
                let marker = if tail.starts_with("**") {
                    "**"
                } else if tail.starts_with("~~") {
                    "~~"
                } else if c == '`' {
                    "`"
                } else if c == '*' {
                    "*"
                } else {
                    continue;
                };
                let Some((inside, _)) = tail[marker.len()..].split_once(marker) else {
                    continue;
                };
                if inside.is_empty() {
                    continue;
                }
                match marker {
                    "**" => {
                        f.font_id = bold(f.font_id.size);
                        f.color = TEXT
                    }
                    "*" => f.italics = true,
                    "~~" => f.strikethrough = Stroke::new(1.0_f32, MUTED),
                    _ => {
                        f.font_id = FontId::monospace(15.5);
                        f.background = rgb(0x2a3039);
                        f.color = rgb(0xe1dfed)
                    }
                }
                (marker.len(), inside, inside.len() + 2 * marker.len())
            };
            out.append(&raw[start..i], &base);
            out.hidden.push((out.len, tail[..n].chars().count()));
            if let Some(target) = link {
                f.color = if c == '#' { LILAC } else { MINT };
                if c != '#' {
                    f.underline = Stroke::new(1.0_f32, rgb(0x397963));
                }
                out.links
                    .push((out.len..out.len + label.chars().count(), target));
            }
            out.append(label, &f);
            out.hidden
                .push((out.len, tail[n + label.len()..used].chars().count()));
            skip = i + used;
            start = skip;
        }
        out.append(&raw[start..], &base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_maps_to_source_character() {
        let inline = Inline::layout(Kind::Text, "**Hi** [[Зима|雪]] #tag", 300.);
        assert_eq!(inline.job.text, "Hi 雪 #tag");
        assert_eq!(inline.hit(3), (14, Some("Зима|雪")));
        assert_eq!(inline.hit(5), (18, Some("#tag")));
    }
}
