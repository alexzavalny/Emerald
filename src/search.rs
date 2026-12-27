use crate::vault::{Entry, Index, title};
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct Hit {
    pub path: String,
    // Byte offset in the lowercased body. A path-only hit has no offset.
    offset: Option<usize>,
}

impl Hit {
    pub fn preview(&self, entry: &Entry) -> String {
        let Some(at) = self.offset else {
            return self.path.chars().take(125).collect();
        };
        // Lowercasing can change byte lengths. Use line and character counts
        // to locate the original text, keeping long lines near the match.
        let Some(before) = entry.search.body().get(..at) else {
            return self.path.clone();
        };
        let line = before.matches('\n').count();
        let column = before.rsplit('\n').next().unwrap_or("").chars().count();
        let text = entry.text.lines().nth(line).unwrap_or(&self.path);
        let start = column.saturating_sub(24);
        let mut snippet = if start > 0 {
            "…".into()
        } else {
            String::new()
        };
        snippet.extend(text.chars().skip(start).take(125));
        snippet
    }
}

pub struct SearchText {
    folded: String,
    body_start: usize,
    words: Vec<Word>,
}

// Keep only the first occurrence of each possible correction. The path precedes
// the body, so a word in both will point to the path.
struct Word {
    start: usize,
    bytes: u8,
    letters: u8,
}

struct Term<'a> {
    text: &'a str,
    letters: usize,
    budget: usize,
}

fn terms(query: &str) -> Vec<Term<'_>> {
    let terms: Vec<_> = query.split_whitespace().map(Term::new).collect();
    // Keep Markdown fragments such as "- [ ]" literal.
    if terms
        .iter()
        .any(|t| !t.text.chars().any(char::is_alphanumeric))
    {
        return vec![];
    }
    terms
}

impl<'a> Term<'a> {
    fn new(text: &'a str) -> Self {
        let letters = text.chars().count();
        let budget = if text.chars().all(char::is_alphabetic) {
            match letters {
                4..=7 => 1,
                8..=32 => 2,
                _ => 0,
            }
        } else {
            0
        };
        Self {
            text,
            letters,
            budget,
        }
    }

    fn correction(&self, note: &SearchText) -> Option<(usize, usize)> {
        for edits in 1..=self.budget {
            for word in &note.words {
                if self.letters.abs_diff(word.letters as usize) > edits {
                    continue;
                }
                let candidate = &note.folded[word.start..word.start + word.bytes as usize];
                if within_edits(self.text, candidate, edits) {
                    return Some((edits, word.start));
                }
            }
        }
        None
    }
}

// Try a deletion, insertion, substitution or adjacent swap at the first
// mismatch. At most two edits, with no allocations per candidate.
fn within_edits(left: &str, right: &str, budget: usize) -> bool {
    if budget == 0 {
        return left == right;
    }
    let (mut a, mut b) = (left.chars(), right.chars());
    loop {
        let (before_a, before_b) = (a.as_str(), b.as_str());
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x == y => continue,
            (Some(x), Some(y)) => {
                let (l, r) = (a.as_str(), b.as_str());
                let next = budget - 1;
                return within_edits(l, r, next)
                    || within_edits(l, before_b, next)
                    || within_edits(before_a, r, next)
                    || (a.next() == Some(y)
                        && b.next() == Some(x)
                        && within_edits(a.as_str(), b.as_str(), next));
            }
            (None, None) => return true,
            (Some(_), None) => return a.count() < budget,
            (None, Some(_)) => return b.count() < budget,
        }
    }
}

impl SearchText {
    pub fn new(path: &str, text: &str) -> Self {
        let mut folded = path.to_lowercase();
        folded.push('\n');
        let body_start = folded.len();
        folded.push_str(&text.to_lowercase());
        let mut seen = HashSet::new();
        let mut words = Vec::new();
        let mut letters = 0usize;
        let mut start = 0;
        for (i, c) in folded.char_indices().chain([(folded.len(), '\0')]) {
            if c.is_alphabetic() {
                letters += 1;
            } else {
                // A 4–32 letter query can match a 3–34 letter word.
                if (3..=34).contains(&letters) && seen.insert(&folded[start..i]) {
                    words.push(Word {
                        start,
                        bytes: (i - start) as u8,
                        letters: letters as u8,
                    });
                }
                start = i + c.len_utf8();
                letters = 0;
            }
        }
        Self {
            folded,
            body_start,
            words,
        }
    }

    fn body(&self) -> &str {
        &self.folded[self.body_start..]
    }

    pub fn matching_line(&self, query: &str) -> Option<usize> {
        let query = query.trim().to_lowercase();
        let (_, offset) = self.find(&query, &terms(&query))?;
        Some(self.body()[..offset?].matches('\n').count())
    }

    fn find(&self, query: &str, terms: &[Term<'_>]) -> Option<((usize, u8), Option<usize>)> {
        let path = &self.folded[..self.body_start - 1];
        if title(path).starts_with(query) {
            return Some(((0, 0), None));
        }
        if path.contains(query) {
            return Some(((0, 1), None));
        }
        if let Some(at) = self.body().find(query) {
            return Some(((0, 2), Some(at)));
        }
        // After literal matches, require every term, in any order.
        if terms.is_empty() {
            return None;
        }
        let mut cost = 1;
        let mut body = None;
        for term in terms {
            let at = if terms.len() > 1
                && let Some(at) = self.folded.find(term.text)
            {
                at
            } else {
                let (edits, at) = term.correction(self)?;
                cost += edits;
                at
            };
            if at >= self.body_start {
                body.get_or_insert(at - self.body_start);
            }
        }
        Some(((cost, u8::from(body.is_some())), body))
    }
}

impl Index {
    pub fn search(&self, query: &str) -> Vec<Hit> {
        let query = query.trim().to_lowercase();
        let terms = terms(&query);
        let mut hits = Vec::new();
        for (path, entry) in &self.notes {
            if let Some((score, offset)) = entry.search.find(&query, &terms) {
                hits.push((score, path, offset));
            }
        }
        hits.sort_unstable();
        hits.into_iter()
            .map(|(_, path, offset)| Hit {
                path: path.clone(),
                offset,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(index: &Index, query: &str) -> Vec<String> {
        index
            .search(query)
            .into_iter()
            .map(|hit| hit.path)
            .collect()
    }

    #[test]
    fn literal_then_reordered_then_typo_matches() {
        let mut index = Index::default();
        index.insert("Archive/Riga.md", "A weeknd away".into());
        index.insert("Journal.md", "Weekend in Riga".into());
        index.insert("Plans.md", "Weekend Riga".into());
        index.insert("Other.md", "Weekend in London".into());
        assert_eq!(
            paths(&index, "weekend riga"),
            ["Plans.md", "Journal.md", "Archive/Riga.md"]
        );
        assert_eq!(
            paths(&index, " rIGA  weekend "),
            ["Journal.md", "Plans.md", "Archive/Riga.md"]
        );
        assert_eq!(
            paths(&index, "weeknd"),
            ["Archive/Riga.md", "Journal.md", "Other.md", "Plans.md"]
        );
        assert!(index.search("riga london").is_empty());
        assert_eq!(index.search("   ").len(), 4);
    }

    #[test]
    fn unicode_small_typos_and_literal_syntax() {
        let mut index = Index::default();
        index.insert(
            "Trips/Packing list.md",
            "Билеты на поезд\nCafés #work\n- [x] Reserve 2026".into(),
        );
        for q in [
            "pakcing",
            "packking",
            "packng",
            "pickIng",
            "поезд БЕЛЕТЫ",
            "cafes",
        ] {
            assert_eq!(paths(&index, q), ["Trips/Packing list.md"], "{q}");
        }
        for q in [
            "lst packing trips",
            "#wrok",
            "2025",
            "- [ ]",
            "пезддд",
            "picnig",
        ] {
            assert!(index.search(q).is_empty(), "{q}");
        }
        for q in [
            "#work",
            "- [x]",
            "Trips/Packing",
            "2026",
            "trips LIST  packing",
        ] {
            assert_eq!(index.search(q).len(), 1, "{q}");
        }
    }

    #[test]
    fn corrections_follow_index_updates_and_long_lines() {
        let mut index = Index::default();
        index.insert(
            "A.md",
            format!("İstanbul\n{} appointment tomorrow", "я".repeat(500)),
        );
        let hits = index.search("appintmnt");
        assert_eq!(hits.len(), 1);
        assert!(
            hits[0]
                .preview(&index.notes["A.md"])
                .contains("appointment")
        );
        index.insert("A.md", "Dinner".into());
        assert!(index.search("appintmnt").is_empty());
        assert_eq!(index.search("diner").len(), 1);
        index.remove("A.md");
        assert!(index.search("diner").is_empty());
    }
}
