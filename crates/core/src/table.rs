use std::{iter::Peekable, str::Split};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    // Row zero is always the header. Each column has a Markdown delimiter.
    pub rows: Vec<Vec<String>>,
    pub delimiters: Vec<String>,
}

fn decode(value: &str) -> String {
    value.trim().replace("\\|", "|").replace("\\\\", "\\")
}

fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    if !line.contains('|') || line.starts_with("```") {
        return None;
    }
    let mut rest = line.strip_prefix('|').unwrap_or(line);
    let mut row = vec![];
    let mut start = 0;
    let mut escaped = false;
    let mut wiki = false;
    for (i, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '[' if rest[i..].starts_with("[[") && rest[i..].contains("]]") => wiki = true,
            ']' if rest[i..].starts_with("]]") => wiki = false,
            '|' if !wiki => {
                row.push(decode(&rest[start..i]));
                start = i + 1;
            }
            _ => {}
        }
    }
    rest = &rest[start..];
    if !rest.is_empty() {
        row.push(decode(rest));
    }
    (!row.is_empty() && (start > 0 || line.starts_with('|'))).then_some(row)
}

fn delimiters(line: &str, columns: usize) -> Option<Vec<String>> {
    let parts = cells(line)?;
    (parts.len() == columns
        && parts.iter().all(|s| {
            let dashes = s.strip_prefix(':').unwrap_or(s);
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            !dashes.is_empty() && dashes.bytes().all(|b| b == b'-')
        }))
    .then_some(parts)
}

impl Table {
    pub fn blank() -> Self {
        Self {
            rows: vec![vec![String::new(); 3]; 3],
            delimiters: vec!["---".into(); 3],
        }
    }

    pub fn parse(header: &str, lines: &mut Peekable<Split<'_, char>>) -> Option<(Self, String)> {
        let first = cells(header)?;
        let columns = first.len();
        let markers = delimiters(lines.peek()?, columns)?;
        let mut source = format!("{header}\n{}", lines.next()?);
        let mut rows = vec![first];
        while let Some(&line) = lines.peek() {
            let Some(row) = cells(line) else { break };
            if row.len() != columns {
                break;
            }
            // Two table blocks may be adjacent after a move or duplication.
            if let Some(next) = lines.clone().nth(1)
                && delimiters(next, columns).is_some()
            {
                break;
            }
            rows.push(row);
            source.push('\n');
            source.push_str(lines.next().unwrap());
        }
        Some((
            Self {
                rows,
                delimiters: markers,
            },
            source,
        ))
    }

    pub fn markdown(&self, indent: &str) -> String {
        let mut out = String::new();
        for row in std::iter::once(&self.rows[0])
            .chain(std::iter::once(&self.delimiters))
            .chain(&self.rows[1..])
        {
            if !out.is_empty() {
                out.push('\n');
                out.push_str(indent);
            }
            out.push('|');
            for value in row {
                out.push(' ');
                for ch in value.chars() {
                    if matches!(ch, '\\' | '|') {
                        out.push('\\');
                    }
                    out.push(ch);
                }
                out.push_str(" |");
            }
        }
        out
    }

    pub fn columns(&self) -> usize {
        self.delimiters.len()
    }

    pub fn insert_row(&mut self, at: usize) {
        self.rows.insert(at, vec![String::new(); self.columns()]);
    }

    pub fn insert_column(&mut self, at: usize) {
        self.delimiters.insert(at, "---".into());
        for row in &mut self.rows {
            row.insert(at, String::new());
        }
    }

    pub fn remove_column(&mut self, at: usize) {
        self.delimiters.remove(at);
        for row in &mut self.rows {
            row.remove(at);
        }
    }

    pub fn paste(&mut self, r: usize, c: usize, text: &str) {
        for (i, line) in text.lines().enumerate() {
            if r + i == self.rows.len() {
                self.insert_row(r + i);
            }
            for (j, value) in line.split('\t').enumerate() {
                if c + j == self.columns() {
                    self.insert_column(c + j);
                }
                self.rows[r + i][c + j] = value.replace('\r', "");
            }
        }
    }

    pub fn from_tsv(text: &str) -> Self {
        let mut table = Self {
            rows: vec![],
            delimiters: vec![],
        };
        table.paste(0, 0, text);
        table
    }

    pub fn tsv(&self) -> String {
        self.rows
            .iter()
            .map(|row| row.join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
