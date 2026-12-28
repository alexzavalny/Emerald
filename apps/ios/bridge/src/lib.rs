use emerald_core::{
    block::{self, Block, Kind},
    properties::Properties,
    vault::{self, Index, folder, title},
};
use std::{
    fs, io,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum VaultError {
    Failed(String),
}
impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Self::Failed(message) = self;
        f.write_str(message)
    }
}
impl From<io::Error> for VaultError {
    fn from(e: io::Error) -> Self {
        Self::Failed(match e.kind() {
            io::ErrorKind::AlreadyExists => "That name is already in use.".into(),
            // Drops the error number and temporary file path that follow the reason.
            _ => {
                let message = e.to_string();
                let reason = message.split(" (os error").next().unwrap_or(&message);
                reason.into()
            }
        })
    }
}
type Result<T> = std::result::Result<T, VaultError>;

#[derive(uniffi::Record)]
pub struct Item {
    pub path: String,
    pub name: String,
    pub is_folder: bool,
}

#[derive(uniffi::Record)]
pub struct Match {
    pub path: String,
    pub name: String,
    pub preview: String,
}

#[derive(uniffi::Record)]
pub struct Property {
    pub name: String,
    pub value: String,
}

#[derive(Debug, PartialEq, uniffi::Enum)]
pub enum BlockKind {
    Text,
    Heading { level: u8 },
    Bullet,
    Number { marker: String },
    Task { done: bool },
    Quote,
    Code,
    Divider,
    Image { target: String },
    Table { rows: Vec<Vec<String>> },
}

#[derive(uniffi::Record)]
pub struct NoteBlock {
    /// First line in the note, counted from 0 with the properties included.
    pub line: u32,
    pub indent: u32,
    pub kind: BlockKind,
    /// Inline Markdown, or the code itself in a code block.
    pub text: String,
}

#[derive(uniffi::Record)]
pub struct Rendered {
    pub properties: Vec<Property>,
    pub blocks: Vec<NoteBlock>,
}

/// Turns `[[Note|label]]` into a standard link with an `emerald:` address.
fn inline(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.find(['`', '[']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let code = rest.strip_prefix('`').and_then(|s| s.find('`'));
        if let Some(end) = code {
            out.push_str(&rest[..end + 2]);
            rest = &rest[end + 2..];
        } else if let Some((inside, after)) =
            rest.strip_prefix("[[").and_then(|s| s.split_once("]]"))
        {
            let (target, label) = inside.split_once('|').unwrap_or((inside, inside));
            out.push('[');
            for c in label.chars() {
                if c.is_ascii_punctuation() {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push_str("](emerald:");
            for b in target.bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
            out.push(')');
            rest = after;
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out + rest
}

/// Splits a note into the same blocks as the Mac app.
#[uniffi::export]
pub fn render(text: String) -> Rendered {
    let text = text.replace("\r\n", "\n");
    let (properties, body) = Properties::split(&text);
    let mut line = properties.lines() as u32;
    let blocks = block::parse(body)
        .into_iter()
        .map(|b| {
            let mut text = inline(b.label());
            let kind = match b.kind() {
                Kind::Text => BlockKind::Text,
                Kind::Heading(n) => BlockKind::Heading { level: n as u8 },
                Kind::Bullet => BlockKind::Bullet,
                Kind::Number => BlockKind::Number {
                    marker: b.prefix.trim().into(),
                },
                Kind::Task(done) => BlockKind::Task { done },
                Kind::Quote => BlockKind::Quote,
                Kind::Code => {
                    let code = b.text.split_once('\n').map_or("", |(_, code)| code);
                    text = code.strip_suffix("```").unwrap_or(code).trim_end().into();
                    BlockKind::Code
                }
                Kind::Divider => BlockKind::Divider,
                Kind::Image => BlockKind::Image {
                    target: b.image().unwrap_or("").into(),
                },
                Kind::Table => BlockKind::Table {
                    rows: b.table.as_ref().map_or(vec![], |t| {
                        let row = |r: &Vec<String>| r.iter().map(|c| inline(c)).collect();
                        t.rows.iter().map(row).collect()
                    }),
                },
            };
            let block = NoteBlock {
                line,
                // A tab counts as one level, like two spaces.
                indent: b
                    .indent()
                    .chars()
                    .map(|c| if c == '\t' { 2 } else { 1 })
                    .sum::<u32>()
                    / 2,
                kind,
                text,
            };
            line += 1 + b.text.matches('\n').count() as u32;
            block
        })
        .collect();
    Rendered {
        properties: properties
            .fields
            .into_iter()
            .map(|(name, value)| Property { name, value })
            .collect(),
        blocks,
    }
}

/// Checks or unchecks the task on a line, leaving the rest of the note as it was.
#[uniffi::export]
pub fn toggle_task(text: String, line: u32) -> String {
    text.split_inclusive('\n')
        .enumerate()
        .map(|(i, s)| {
            let mut b = Block::parse(s);
            if i == line as usize && matches!(b.kind(), Kind::Task(_)) {
                b.toggle();
            }
            b.prefix + &b.text
        })
        .collect()
}

#[derive(uniffi::Object)]
pub struct Vault {
    root: PathBuf,
    index: Mutex<Index>,
}

impl Vault {
    fn index(&self) -> MutexGuard<'_, Index> {
        self.index.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl Vault {
    #[uniffi::constructor]
    pub fn new(root: String) -> Result<Self> {
        // Resolves /var to /private/var, as the Mac app does for its vault.
        let root = PathBuf::from(root).canonicalize()?;
        fs::read_dir(&root)?;
        let index = Mutex::new(Index::scan(&root));
        Ok(Self { root, index })
    }

    /// Reads the folder again. Returns the number of files and folders that could not be read.
    pub fn refresh(&self) -> u32 {
        let index = Index::scan(&self.root);
        let errors = index.errors as u32;
        *self.index() = index;
        errors
    }

    /// The direct children of a folder, folders first. An empty path is the vault itself.
    pub fn list(&self, parent: String) -> Vec<Item> {
        let index = self.index();
        let children = |paths: Vec<&String>, is_folder: bool| {
            let mut items: Vec<_> = paths
                .into_iter()
                .filter(|p| folder(p) == parent)
                .map(|p| Item {
                    path: p.clone(),
                    name: if is_folder {
                        p.rsplit('/').next().unwrap_or(p).into()
                    } else {
                        title(p).into()
                    },
                    is_folder,
                })
                .collect();
            items.sort_by_cached_key(|i| i.name.to_lowercase());
            items
        };
        let mut items = children(index.folders.iter().collect(), true);
        items.extend(children(index.notes.keys().collect(), false));
        items
    }

    pub fn search(&self, query: String) -> Vec<Match> {
        let index = self.index();
        index
            .search(&query)
            .into_iter()
            .take(50)
            .map(|hit| Match {
                name: title(&hit.path).into(),
                preview: hit.preview(&index.notes[&hit.path]),
                path: hit.path,
            })
            .collect()
    }

    pub fn read(&self, path: String) -> Result<String> {
        Ok(fs::read_to_string(vault::checked(&self.root, &path)?)?)
    }

    /// The note a link points to, if there is one.
    pub fn resolve(&self, from: String, link: String) -> Option<String> {
        self.index().resolve(&from, &link).map(Into::into)
    }

    /// The file for a picture in a note. Web addresses and paths outside the vault have none.
    pub fn image_file(&self, note: String, target: String) -> Option<String> {
        let target = target.replace("%20", " ");
        let path = match folder(&note) {
            "" => target,
            dir => format!("{dir}/{target}"),
        };
        let file = vault::checked(&self.root, &path).ok()?;
        file.is_file().then(|| file.to_string_lossy().into())
    }

    /// Creates an empty note and returns its path.
    pub fn create(&self, parent: String, name: String) -> Result<String> {
        let mut path = vault::note_path(&name)?;
        if !parent.is_empty() {
            path = format!("{parent}/{path}");
        }
        vault::create(&self.root, &path, b"")?;
        self.index().insert(&path, String::new());
        Ok(path)
    }

    /// Saves a note and returns the path that now holds `text`. This is a new note when the
    /// original was changed or removed elsewhere, so neither version is lost.
    pub fn save(&self, path: String, original: String, text: String) -> Result<String> {
        let file = vault::checked(&self.root, &path)?;
        let Err(error) = vault::replace(&file, text.as_bytes(), Some(&original)) else {
            self.index().insert(&path, text);
            return Ok(path);
        };
        match fs::read(&file) {
            Ok(disk) if disk == original.as_bytes() => return Err(error.into()),
            // Someone else already saved the same text.
            Ok(disk) if disk == text.as_bytes() => return Ok(path),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(error.into()),
        }
        let stem = path.strip_suffix(".md").unwrap_or(&path);
        for n in 1.. {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            let copy = format!("{stem} (conflict{suffix}).md");
            match vault::create(&self.root, &copy, text.as_bytes()) {
                Ok(()) => {
                    self.index().insert(&copy, text);
                    return Ok(copy);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(root: &std::path::Path) -> Vault {
        Vault::new(root.to_string_lossy().into()).unwrap()
    }

    #[test]
    fn browse_create_and_search() {
        let dir = tempfile::tempdir().unwrap();
        vault::create(dir.path(), "Trips/Riga/Food.md", b"Central market").unwrap();
        vault::create(dir.path(), "b.md", b"").unwrap();
        let v = open(dir.path());
        assert_eq!(v.create("".into(), "A".into()).unwrap(), "A.md");
        assert_eq!(
            v.create("Trips".into(), "Plan".into()).unwrap(),
            "Trips/Plan.md"
        );
        assert!(v.create("".into(), "A".into()).is_err());
        assert!(v.create("".into(), "../A".into()).is_err());
        let names = |p: &str| -> Vec<_> { v.list(p.into()).into_iter().map(|i| i.name).collect() };
        assert_eq!(names(""), ["Trips", "A", "b"]);
        assert_eq!(names("Trips"), ["Riga", "Plan"]);
        let hits = v.search("markt".into());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].preview, "Central market");
    }

    #[test]
    fn render_and_toggle() {
        let note = "---\r\nplace: Riga\r\n---\r\n## Trail\r\n```\r\n- [ ] code\r\n```\r\n  - [ ] See [[Lake|the lake]] ^a1\r\n| A | B |\r\n| --- | --- |\r\n| `[[x]]` | 2 |\r\n3. End";
        let r = render(note.into());
        assert_eq!(r.properties[0].value, "Riga");
        let lines: Vec<_> = r.blocks.iter().map(|b| b.line).collect();
        assert_eq!(lines, [3, 4, 7, 8, 11]);
        assert_eq!(r.blocks[0].kind, BlockKind::Heading { level: 2 });
        assert_eq!(r.blocks[1].text, "- [ ] code");
        assert_eq!(r.blocks[2].indent, 1);
        assert_eq!(r.blocks[2].text, "See [the lake](emerald:%4C%61%6B%65)");
        assert_eq!(
            r.blocks[3].kind,
            BlockKind::Table {
                rows: vec![
                    vec!["A".into(), "B".into()],
                    vec!["`[[x]]`".into(), "2".into()]
                ]
            }
        );
        let done = toggle_task(note.into(), 7);
        assert_eq!(done, note.replace("- [ ] See", "- [x] See"));
        assert_eq!(toggle_task(done, 7), note);
        assert_eq!(toggle_task(note.into(), 3), note);
        assert_eq!(inline("a [ `b [[c]] é"), "a [ `b [c](emerald:%63) é");
    }

    #[test]
    fn links_and_pictures() {
        let dir = tempfile::tempdir().unwrap();
        vault::create(dir.path(), "Trips/A.md", b"").unwrap();
        vault::create(dir.path(), "Trips/Assets/My map.png", b"x").unwrap();
        let v = open(dir.path());
        assert_eq!(
            v.resolve("B.md".into(), "a#Top".into()).unwrap(),
            "Trips/A.md"
        );
        let image = |t: &str| v.image_file("Trips/A.md".into(), t.into());
        assert!(image("Assets/My%20map.png").is_some());
        assert!(image("../secret.png").is_none());
        assert!(image("https://example.com/a.png").is_none());
    }

    #[test]
    fn saving_never_loses_either_version() {
        let dir = tempfile::tempdir().unwrap();
        vault::create(dir.path(), "A.md", b"one").unwrap();
        let v = open(dir.path());
        let save = |old: &str, new: &str| v.save("A.md".into(), old.into(), new.into()).unwrap();
        let read = |p: &str| v.read(p.into()).unwrap();
        assert_eq!(save("one", "two"), "A.md");
        assert_eq!(read("A.md"), "two");
        assert_eq!(save("one", "two"), "A.md");
        // Changed elsewhere, twice, then deleted elsewhere.
        assert_eq!(save("one", "mine"), "A (conflict).md");
        assert_eq!(save("one", "again"), "A (conflict 2).md");
        assert_eq!(read("A.md"), "two");
        assert_eq!(read("A (conflict).md"), "mine");
        fs::remove_file(dir.path().join("A.md")).unwrap();
        assert_eq!(save("two", "late"), "A (conflict 3).md");
        assert_eq!(v.refresh(), 0);
        assert_eq!(v.list("".into()).len(), 3);
    }
}
