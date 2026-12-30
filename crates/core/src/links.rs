//! Keeps links pointing at the same notes and files when something moves.
use crate::vault::{self, Index, checked, folder, relative, title, unescape, wiki_target};
use std::{io, path::Path};

#[derive(Default)]
pub struct Moved {
    /// The new path and text of every note whose links changed.
    pub updated: Vec<(String, String)>,
    /// Notes left alone because their file no longer matches the index.
    pub skipped: usize,
}

struct Move<'a> {
    old: &'a str,
    new: &'a str,
    is_dir: bool,
}

impl Move<'_> {
    fn path(&self, path: &str) -> String {
        match path.strip_prefix(self.old) {
            Some(rest) if rest.is_empty() || (self.is_dir && rest.starts_with('/')) => {
                format!("{}{rest}", self.new)
            }
            _ => path.into(),
        }
    }
}

impl Index {
    /// Moves an item, or trashes it without `new`, then rewrites the links the move would break.
    /// The index itself still describes the vault before the move.
    pub fn move_item(
        &self,
        root: &Path,
        old: &str,
        new: Option<&str>,
        is_dir: bool,
    ) -> io::Result<Moved> {
        let edits = new.map_or(vec![], |new| self.relink(root, &Move { old, new, is_dir }));
        vault::move_item(root, old, new, is_dir)?;
        let mut moved = Moved::default();
        for (path, before, text) in edits {
            let saved = checked(root, &path)
                .and_then(|file| vault::replace(&file, text.as_bytes(), Some(before)));
            match saved {
                Ok(()) => moved.updated.push((path, text)),
                Err(_) => moved.skipped += 1,
            }
        }
        Ok(moved)
    }

    fn relink(&self, root: &Path, change: &Move) -> Vec<(String, &str, String)> {
        let mut after = Index::default();
        for path in self.notes.keys() {
            let path = change.path(path);
            let name = title(&path).to_lowercase();
            after.names.entry(name).or_default().push(path);
        }
        self.notes
            .iter()
            .filter_map(|(from, entry)| {
                let dest = change.path(from);
                let text = rewrite(&entry.text, |link, wiki| {
                    self.note_link(&after, change, (from, &dest), link, wiki)
                        .or_else(|| {
                            (!wiki)
                                .then(|| file_link(root, change, (from, &dest), link))
                                .flatten()
                        })
                });
                let cover = entry
                    .properties
                    .cover()
                    .and_then(|cover| file_link(root, change, (from, &dest), cover))
                    .map(|cover| {
                        let text = text.as_deref().unwrap_or(&entry.text);
                        with_cover(text, entry.properties.lines(), &unescape(&cover))
                    });
                Some((dest, entry.text.as_str(), cover.or(text)?))
            })
            .collect()
    }

    fn note_link(
        &self,
        after: &Index,
        change: &Move,
        (from, dest): (&str, &str),
        link: &str,
        wiki: bool,
    ) -> Option<String> {
        let target = wiki_target(link);
        let name = unescape(target);
        let note = change.path(self.resolve(from, &name)?);
        let finds = |name: &str| after.resolve(dest, name) == Some(&note);
        if finds(&name) {
            return None;
        }
        // Prefer the short name. A leading slash singles out a note at the top of the vault.
        let path = &note[..note.len() - 3];
        let mut new = [title(&note), path, &format!("/{path}")]
            .into_iter()
            .skip(usize::from(name.contains('/')))
            .find(|name| finds(name))?
            .to_owned();
        if target.ends_with(".md") {
            new.push_str(".md");
        }
        if !wiki {
            new = escape(&new);
        }
        Some(link.replacen(target, &new, 1))
    }
}

/// A picture or other file, relative to the note.
fn file_link(root: &Path, change: &Move, (from, dest): (&str, &str), link: &str) -> Option<String> {
    for target in [link, link.split('#').next()?] {
        let file = relative(from, target)?;
        let new = change.path(&file);
        if relative(dest, target).as_ref() == Some(&new) || !root.join(&file).is_file() {
            continue;
        }
        let mut dir: Vec<_> = folder(dest).split('/').filter(|p| !p.is_empty()).collect();
        let mut parts: Vec<_> = new.split('/').collect();
        while parts.len() > 1 && dir.first() == Some(&parts[0]) {
            dir.remove(0);
            parts.remove(0);
        }
        let path = escape(&format!("{}{}", "../".repeat(dir.len()), parts.join("/")));
        return Some(format!("{path}{}", &link[target.len()..]));
    }
    None
}

/// Replaces only the cover's line, so this also works beside properties too complex to edit.
fn with_cover(text: &str, lines: usize, cover: &str) -> String {
    text.split_inclusive('\n')
        .enumerate()
        .map(|(i, line)| {
            if i < lines && line.starts_with("cover:") {
                let end = &line[line.trim_end().len()..];
                format!("cover: {}{end}", serde_json::json!(cover))
            } else {
                line.into()
            }
        })
        .collect()
}

fn escape(path: &str) -> String {
    path.replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
}

/// Offers the inside of each `[[link]]` and `](link)` outside code to `change`.
/// Returns nothing when no link changed.
fn rewrite(text: &str, mut change: impl FnMut(&str, bool) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut copied = 0;
    let mut start = 0;
    let mut code = false;
    for line in text.split_inclusive('\n') {
        let base = start;
        start += line.len();
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        let mut i = 0;
        while !code && let Some(c) = line[i..].chars().next() {
            let tail = &line[i..];
            if c == '`' {
                let ticks = tail.len() - tail.trim_start_matches('`').len();
                let end = tail[ticks..].find(&tail[..ticks]);
                i += ticks + end.map_or(0, |end| end + ticks);
                continue;
            }
            let wiki = tail.starts_with("[[");
            if !wiki && !tail.starts_with("](") {
                i += c.len_utf8();
                continue;
            }
            i += 2;
            let close = if wiki { "]]" } else { ")" };
            let Some(len) = line[i..].find(close) else {
                continue;
            };
            if let Some(new) = change(&line[i..i + len], wiki) {
                out.push_str(&text[copied..base + i]);
                out.push_str(&new);
                copied = base + i + len;
            }
            i += len + close.len();
        }
    }
    (copied > 0).then(|| out + &text[copied..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Index) {
        let tmp = tempfile::tempdir().unwrap();
        for (path, text) in files {
            vault::create(tmp.path(), path, text.as_bytes()).unwrap();
        }
        let idx = Index::scan(tmp.path());
        (tmp, idx)
    }

    #[test]
    fn rename_updates_every_kind_of_link() {
        let (tmp, idx) = vault(&[
            ("Work/Plan.md", "Me: [[Plan#Top]]"),
            (
                "A.md",
                "---\r\nup: \"[[Plan]]\"\r\n---\r\n**[[plan#Top|the plan]]** [[Work/Plan.md]] [x](Work/Plan.md#Top)\r\n\
                 | [[Plan\\|p]] | [[Planet]] |\r\n`[[Plan]]` [web](https://a.b/Plan)\r\n```\r\n[[Plan]]\r\n```\r\n[[Plan]]",
            ),
        ]);
        let moved = idx
            .move_item(tmp.path(), "Work/Plan.md", Some("Big (new) idea.md"), false)
            .unwrap();
        assert_eq!((moved.updated.len(), moved.skipped), (2, 0));
        assert_eq!(
            fs::read_to_string(tmp.path().join("A.md")).unwrap(),
            "---\r\nup: \"[[Big (new) idea]]\"\r\n---\r\n**[[Big (new) idea#Top|the plan]]** [[Big (new) idea.md]] [x](Big%20%28new%29%20idea.md#Top)\r\n\
             | [[Big (new) idea\\|p]] | [[Planet]] |\r\n`[[Plan]]` [web](https://a.b/Plan)\r\n```\r\n[[Plan]]\r\n```\r\n[[Big (new) idea]]",
        );
        let idx = Index::scan(tmp.path());
        assert_eq!(idx.backlinks("Big (new) idea.md").len(), 1);
        assert_eq!(
            idx.resolve("A.md", "/Big (new) idea.md"),
            Some("Big (new) idea.md")
        );
    }

    #[test]
    fn moving_keeps_pictures_and_same_named_notes() {
        let picture = "![m](Assets/My%20map.png) ![f](imdb:tt0133093) [[Todo]] [[Other]]";
        let (tmp, idx) = vault(&[
            ("Trips/Riga.md", picture),
            ("Trips/Todo.md", "trips"),
            ("Trips/Assets/My map.png", "x"),
            ("Work/Todo.md", "work"),
            ("Home.md", "[[Riga]] ![m](Trips/Assets/My%20map.png)"),
        ]);
        let read = |p: &str| fs::read_to_string(tmp.path().join(p)).unwrap();
        idx.move_item(tmp.path(), "Trips/Riga.md", Some("Work/Riga.md"), false)
            .unwrap();
        // The plain name would now find Work/Todo.
        assert_eq!(
            read("Work/Riga.md"),
            "![m](../Trips/Assets/My%20map.png) ![f](imdb:tt0133093) [[Trips/Todo]] [[Other]]"
        );
        assert_eq!(
            relative("Work/Riga.md", "../Trips/Assets/My%20map.png").unwrap(),
            "Trips/Assets/My map.png"
        );
        assert_eq!(relative("Work/Riga.md", "../../x.png"), None);
        assert!(read("Home.md").starts_with("[[Riga]]"));
        let idx = Index::scan(tmp.path());
        idx.move_item(tmp.path(), "Trips", Some("Old/Trips"), true)
            .unwrap();
        assert!(read("Work/Riga.md").starts_with("![m](../Old/Trips/Assets/My%20map.png)"));
        assert!(read("Work/Riga.md").contains("[[Old/Trips/Todo]]"));
        assert_eq!(
            read("Home.md"),
            "[[Riga]] ![m](Old/Trips/Assets/My%20map.png)"
        );
    }

    #[test]
    fn covers_follow_moves() {
        let note =
            "---\r\ntags:\r\n  - a\r\ncover: Assets/My map.png\r\n---\r\ncover: Assets/My map.png";
        let (tmp, idx) = vault(&[
            ("Trips/A.md", note),
            ("Trips/Assets/My map.png", "x"),
            ("Book.md", "---\ncover: hardback\n---\n"),
        ]);
        let moved = idx
            .move_item(tmp.path(), "Trips/A.md", Some("A.md"), false)
            .unwrap();
        assert_eq!(moved.updated.len(), 1);
        let text = fs::read_to_string(tmp.path().join("A.md")).unwrap();
        assert_eq!(
            text,
            note.replacen("Assets/My map.png", "\"Trips/Assets/My map.png\"", 1)
        );
        let idx = Index::scan(tmp.path());
        assert_eq!(
            idx.notes["A.md"].properties.cover(),
            Some("Trips/Assets/My map.png")
        );
        assert_eq!(idx.notes["Book.md"].properties.cover(), None);
    }

    #[test]
    fn outside_edits_are_never_overwritten() {
        let (tmp, idx) = vault(&[("A.md", "[[B]]"), ("B.md", "")]);
        fs::write(tmp.path().join("A.md"), "[[B]] newer").unwrap();
        let moved = idx
            .move_item(tmp.path(), "B.md", Some("C.md"), false)
            .unwrap();
        assert_eq!((moved.updated.len(), moved.skipped), (0, 1));
        assert_eq!(
            fs::read_to_string(tmp.path().join("A.md")).unwrap(),
            "[[B]] newer"
        );
    }
}
