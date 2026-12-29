use crate::table::Table;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Heading(usize),
    Bullet,
    Number,
    Task(bool),
    Quote,
    Code,
    Divider,
    Image,
    Live,
    Table,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub prefix: String,
    pub text: String,
    // Preserve the original spelling of imported tables until the first edit.
    pub table: Option<Arc<Table>>,
    // View state travels with the block through edits and moves, never into Markdown.
    pub folded: bool,
}

impl Block {
    pub fn parse(line: &str) -> Self {
        let s = line.trim_start_matches([' ', '\t']);
        let n = if ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "* [X] "]
            .iter()
            .any(|p| s.starts_with(p))
        {
            6
        } else if ["- ", "* ", "+ ", "> "].iter().any(|p| s.starts_with(p)) {
            2
        } else if (1..=6).contains(&s.bytes().take_while(|&b| b == b'#').count())
            && s.trim_start_matches('#').starts_with(' ')
        {
            s.len() - s.trim_start_matches('#').len() + 1
        } else if let Some((num, _)) = s.split_once(". ")
            && !num.is_empty()
            && num.bytes().all(|b| b.is_ascii_digit())
        {
            num.len() + 2
        } else {
            0
        };
        let (prefix, text) = line.split_at(line.len() - s.len() + n);
        Self {
            prefix: prefix.into(),
            text: text.into(),
            table: None,
            folded: false,
        }
    }
    pub fn from_table(prefix: String, table: Table) -> Self {
        Self {
            text: table.markdown(&prefix),
            prefix,
            table: Some(Arc::new(table)),
            folded: false,
        }
    }
    pub fn indent(&self) -> &str {
        &self.prefix[..self.prefix.len() - self.prefix.trim_start().len()]
    }
    pub fn kind(&self) -> Kind {
        if self.table.is_some() {
            return Kind::Table;
        }
        let p = self.prefix.trim_start();
        if p.starts_with('#') {
            Kind::Heading(p.len() - 1)
        } else if p.contains('[') {
            Kind::Task(!p.contains("[ ]"))
        } else if p.starts_with('>') {
            Kind::Quote
        } else if p.ends_with(". ") {
            Kind::Number
        } else if !p.is_empty() {
            Kind::Bullet
        } else if self.text.starts_with("```") {
            Kind::Code
        } else if self.text == "---" {
            Kind::Divider
        } else if self.image().is_some() {
            if crate::live_block::LiveBlockRef::parse(&self.text).is_some() {
                Kind::Live
            } else {
                Kind::Image
            }
        } else {
            Kind::Text
        }
    }
    pub fn image(&self) -> Option<&str> {
        self.text
            .strip_prefix("![")?
            .strip_suffix(')')?
            .split_once("](")
            .map(|p| p.1)
    }
    pub fn reference(&self) -> Option<(&str, &str)> {
        if self.table.is_some() {
            return None;
        }
        let (body, id) = self.text.rsplit_once(" ^")?;
        (!id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .then_some((body, id))
    }
    pub fn label(&self) -> &str {
        self.reference().map_or(&self.text, |(body, _)| body)
    }
    pub fn fold_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.prefix.hash(&mut h);
        self.text.hash(&mut h);
        h.finish()
    }
    pub fn convert(&mut self, marker: &str) {
        let indent = self.indent().to_owned();
        if self.kind() == Kind::Code
            && let Some((_, body)) = self.text.split_once('\n')
        {
            self.text = body.strip_suffix("\n```").unwrap_or(body).to_owned();
        } else if self.kind() == Kind::Divider {
            self.text.clear();
        }
        self.prefix = indent;
        match marker {
            "---" if self.text.is_empty() => self.text = "---".into(),
            "---" => {}
            "```" => self.text = format!("```\n{}\n```", self.text),
            _ => self.prefix.push_str(marker),
        }
    }
    pub fn autocomplete(&mut self) -> usize {
        if self.kind() == Kind::Bullet
            && (self.text == "[ ] " || self.text == "[x] " || self.text == "[X] ")
        {
            self.prefix.push_str(&std::mem::take(&mut self.text));
            return 4;
        }
        if self.prefix.trim().is_empty() {
            if self.text == "[] " || self.text == "[ ] " {
                let n = self.text.len();
                self.convert("- [ ] ");
                self.text.clear();
                return n;
            }
            let parsed = Self::parse(&self.text);
            if !parsed.prefix.trim().is_empty() {
                let n = parsed.prefix.chars().count();
                self.prefix.push_str(&parsed.prefix);
                self.text = parsed.text;
                return n;
            }
        }
        0
    }
    pub fn toggle(&mut self) {
        let new = if self.kind() == Kind::Task(true) {
            "[ ]"
        } else {
            "[x]"
        };
        let start = self.prefix.find('[').unwrap();
        self.prefix.replace_range(start..start + 3, new);
    }
    pub fn next_prefix(&self) -> String {
        match self.kind() {
            Kind::Task(_) => format!("{}- [ ] ", self.indent()),
            Kind::Bullet | Kind::Quote => self.prefix.clone(),
            Kind::Number => {
                let n = self
                    .prefix
                    .trim()
                    .trim_end_matches('.')
                    .parse::<u64>()
                    .unwrap_or(0);
                format!("{}{}. ", self.indent(), n.saturating_add(1))
            }
            _ => self.indent().into(),
        }
    }
}

pub fn parse(input: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut lines = input.split('\n').peekable();
    while let Some(line) = lines.next() {
        let mut b = Block::parse(line);
        if b.kind() == Kind::Code {
            for next in lines.by_ref() {
                b.text.push('\n');
                b.text.push_str(next);
                if next.trim() == "```" {
                    break;
                }
            }
        } else if b.kind() == Kind::Text
            && let Some((table, source)) = Table::parse(&b.text, &mut lines)
        {
            b.text = source;
            b.table = Some(Arc::new(table));
        }
        blocks.push(b);
    }
    blocks
}
