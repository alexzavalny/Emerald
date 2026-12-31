use emerald_core::{
    block::{self, Block, Kind},
    inline::{self, Style},
    properties::{self, Properties},
    vault::{self, Index, folder, title},
};
use std::{
    fs, io,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

mod live;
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

/// Positions count UTF-16 units, as UIKit does.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TextRange {
    pub start: u32,
    pub length: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum TextStyle {
    Bold,
    Italic,
    Strike,
    Code,
    Link { target: String },
    Tag,
    PropertyName,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StyledRange {
    pub range: TextRange,
    pub style: TextStyle,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TableCell {
    pub text: String,
    pub hidden: Vec<TextRange>,
    pub styles: Vec<StyledRange>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum BlockKind {
    Text,
    Heading { level: u8 },
    Bullet,
    Number,
    Task { done: bool },
    Quote,
    Code,
    Divider,
    Live { reference: live::LiveReference },
    Image { target: String },
    Table { rows: Vec<Vec<TableCell>> },
    Properties,
}

/// How to draw one block. Blocks follow each other with one line break in between, and
/// ranges count from the start of their block.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StyledBlock {
    pub length: u32,
    /// Length of the list, quote or heading marker with its indent.
    pub prefix: u32,
    pub indent: u32,
    pub kind: BlockKind,
    /// Markdown syntax to hide while the block is not being edited. It may include the
    /// line break after the block.
    pub hidden: Vec<TextRange>,
    pub styles: Vec<StyledRange>,
}

fn units(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn range(s: &str, bytes: std::ops::Range<usize>) -> TextRange {
    TextRange {
        start: units(&s[..bytes.start]),
        length: units(&s[bytes]),
    }
}

/// Inline styles of `s`, skipping the marker before byte `from`.
fn styles(s: &str, from: usize) -> (Vec<TextRange>, Vec<StyledRange>) {
    let mut hidden = Vec::new();
    let mut styles = Vec::new();
    for span in inline::spans(&s[from..]) {
        let (outer, inner) = (
            from + span.outer.start..from + span.outer.end,
            from + span.inner.start..from + span.inner.end,
        );
        for syntax in [outer.start..inner.start, inner.end..outer.end] {
            if !syntax.is_empty() {
                hidden.push(range(s, syntax));
            }
        }
        styles.push(StyledRange {
            range: range(s, inner),
            style: match span.style {
                Style::Bold => TextStyle::Bold,
                Style::Italic => TextStyle::Italic,
                Style::Strike => TextStyle::Strike,
                Style::Code => TextStyle::Code,
                Style::Link(target) => TextStyle::Link { target },
                Style::Tag(_) => TextStyle::Tag,
            },
        });
    }
    (hidden, styles)
}

fn properties_block(raw: &str) -> StyledBlock {
    let mut hidden = Vec::new();
    let mut styles = Vec::new();
    let mut at = 0;
    for line in raw.split_inclusive('\n') {
        let end = at + line.len();
        if line.trim_end() == "---" {
            hidden.push(range(raw, at..end));
        } else if let Some(colon) = line.find(':') {
            styles.push(StyledRange {
                range: range(raw, at..at + colon + 1),
                style: TextStyle::PropertyName,
            });
        }
        at = end;
    }
    StyledBlock {
        length: units(raw.strip_suffix('\n').unwrap_or(raw)),
        prefix: 0,
        indent: 0,
        kind: BlockKind::Properties,
        hidden,
        styles,
    }
}

fn styled(b: &Block) -> StyledBlock {
    let source = format!("{}{}", b.prefix, b.text);
    let length = units(&source);
    let all = TextRange {
        start: 0,
        length: length + 1,
    };
    let from = b.prefix.len();
    let (mut hidden, mut spans) = (vec![], vec![]);
    let kind = match b.kind() {
        Kind::Code => {
            // Hide the lines with the fences, including their line breaks.
            let first = source.find('\n').map_or(source.len(), |n| n + 1);
            hidden.push(range(&source, 0..first));
            if let Some(last) = source.rfind('\n')
                && last + 1 >= first
                && source[last + 1..].trim() == "```"
            {
                let start = units(&source[..=last]);
                hidden.push(TextRange {
                    start,
                    length: length + 1 - start,
                });
            }
            BlockKind::Code
        }
        Kind::Divider => {
            hidden.push(range(&source, 0..source.len()));
            BlockKind::Divider
        }
        Kind::Live => {
            hidden.push(all);
            let r = emerald_core::live_block::LiveBlockRef::parse(&b.text).unwrap();
            BlockKind::Live {
                reference: r.into(),
            }
        }
        Kind::Image => {
            hidden.push(all);
            BlockKind::Image {
                target: b.image().unwrap_or("").into(),
            }
        }
        Kind::Table => {
            hidden.push(all);
            let cell = |text: &String| {
                let (hidden, styles) = styles(text, 0);
                TableCell {
                    text: text.clone(),
                    hidden,
                    styles,
                }
            };
            BlockKind::Table {
                rows: b.table.as_ref().map_or(vec![], |t| {
                    t.rows
                        .iter()
                        .map(|r| r.iter().map(cell).collect())
                        .collect()
                }),
            }
        }
        kind => {
            // Numbers carry meaning, so only their indent is hidden.
            let marker = if kind == Kind::Number {
                b.indent().len()
            } else {
                from
            };
            if marker > 0 {
                hidden.push(range(&source, 0..marker));
            }
            let label = from + b.label().len();
            let (syntax, found) = styles(&source[..label], from);
            hidden.extend(syntax);
            spans = found;
            if label < source.len() {
                hidden.push(range(&source, label..source.len()));
            }
            match kind {
                Kind::Heading(level) => BlockKind::Heading { level: level as u8 },
                Kind::Bullet => BlockKind::Bullet,
                Kind::Number => BlockKind::Number,
                Kind::Task(done) => BlockKind::Task { done },
                Kind::Quote => BlockKind::Quote,
                _ => BlockKind::Text,
            }
        }
    };
    StyledBlock {
        length,
        prefix: units(&b.prefix),
        // A tab counts as one level, like two spaces.
        indent: b
            .indent()
            .chars()
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum::<u32>()
            / 2,
        kind,
        hidden,
        styles: spans,
    }
}

/// Splits a note into the same blocks and styles as the Mac app.
#[uniffi::export]
pub fn style_note(text: String) -> Vec<StyledBlock> {
    let (properties, body) = Properties::split(&text);
    let mut blocks = Vec::new();
    if properties.lines() > 0 {
        let raw = &text[..text.len() - body.len()];
        blocks.push(properties_block(raw));
        if !raw.ends_with('\n') {
            return blocks;
        }
    }
    blocks.extend(block::parse(body).iter().map(styled));
    blocks
}

/// The marker for the line after a list item or quote, or nothing if the item is empty and
/// Return should end the list.
#[uniffi::export]
pub fn next_marker(line: String) -> Option<String> {
    let b = Block::parse(&line);
    (!b.text.is_empty()).then(|| b.next_prefix())
}

/// Checks or unchecks a task.
#[uniffi::export]
pub fn toggle_task(line: String) -> String {
    let mut b = Block::parse(&line);
    if matches!(b.kind(), Kind::Task(_)) {
        b.toggle();
    }
    b.prefix + &b.text
}

#[uniffi::export]
pub fn edit_table(original: String, rows: Vec<Vec<String>>) -> Option<String> {
    let blocks = block::parse(&original);
    let first = blocks.first()?;
    let mut table = first.table.as_deref()?.clone();
    let width = rows.first()?.len();
    if width == 0 || rows.iter().any(|r| r.len() != width) {
        return None;
    }
    table.delimiters.resize(width, "---".into());
    table.rows = rows;
    Some(format!(
        "{}{}",
        first.indent(),
        table.markdown(first.indent())
    ))
}

#[uniffi::export]
pub fn fields(text: String) -> Option<std::collections::HashMap<String, String>> {
    let (props, _) = Properties::split(&text);
    (!props.locked).then(|| props.fields.into_iter().collect())
}

#[uniffi::export]
pub fn edit_field(text: String, key: String, value: Option<String>) -> Option<String> {
    let (mut props, body) = Properties::split(&text);
    if props.locked || !emerald_core::properties::valid_key(&key) {
        return None;
    }
    props.set(&key, value.as_deref(), false);
    Some(props.join(body, false))
}

#[uniffi::export]
pub fn secret_payload(text: String) -> Option<String> {
    properties::secret_payload(&text).map(Into::into)
}

#[uniffi::export]
pub fn note_body(text: String) -> String {
    Properties::split(&text).1.into()
}

/// The properties of `text` above another body.
#[uniffi::export]
pub fn replace_body(text: String, body: String) -> String {
    Properties::split(&text)
        .0
        .join(&body, text.contains("\r\n"))
}

/// Marks a note as encrypted and puts the encrypted text in place of its body.
#[uniffi::export]
pub fn seal_note(text: String, payload: String) -> String {
    let crlf = text.contains("\r\n");
    let mut props = Properties::split(&text).0;
    props.set("encrypted", Some("true"), crlf);
    props.join(&format!("{}{payload}", properties::SECRET), crlf)
}

#[derive(uniffi::Record)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub paths: Vec<String>,
    pub cells: Vec<Vec<String>>,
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
        let mut current = self.index();
        let index = Index::scan(&self.root);
        let errors = index.errors as u32;
        *current = index;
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

    pub fn backlinks(&self, path: String) -> Vec<Match> {
        self.index()
            .backlinks(&path)
            .into_iter()
            .map(|(path, preview)| Match {
                name: title(&path).into(),
                path,
                preview,
            })
            .collect()
    }

    pub fn queries(&self) -> Vec<String> {
        self.index().queries.iter().cloned().collect()
    }

    pub fn run_query(
        &self,
        path: String,
        sort: Option<String>,
        descending: bool,
    ) -> Result<QueryResult> {
        use emerald_core::query::{View, value};
        let mut view: View = serde_json::from_str(&self.read(path)?)
            .map_err(|error| VaultError::Failed(error.to_string()))?;
        if let Some(key) = sort {
            view.sort = key;
            view.descending = descending;
        }
        let index = self.index();
        let paths: Vec<_> = view.rows(&index).into_iter().cloned().collect();
        let cells = paths
            .iter()
            .map(|p| {
                view.columns
                    .iter()
                    .map(|column| value(p, &index.notes[p], column).to_string())
                    .collect()
            })
            .collect();
        Ok(QueryResult {
            columns: view.columns,
            paths,
            cells,
        })
    }

    pub fn summary(&self, path: String) -> Option<String> {
        let index = self.index();
        let entry = index.notes.get(&path)?;
        if properties::secret_payload(&entry.text).is_some() {
            return Some("Encrypted".into());
        }
        Some(
            Properties::split(&entry.text)
                .1
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .trim_start_matches(['#', ' ', '>'])
                .chars()
                .take(140)
                .collect(),
        )
    }

    pub fn create_folder(&self, path: String) -> Result<()> {
        vault::create_folder(&self.root, &path)?;
        self.refresh();
        Ok(())
    }

    /// Moves an item and updates links to it. Returns how many notes with links were left
    /// alone because their files changed elsewhere.
    pub fn relocate(
        &self,
        path: String,
        destination: Option<String>,
        directory: bool,
    ) -> Result<u32> {
        if let Some(target) = &destination
            && directory
            && target.starts_with(&format!("{path}/"))
        {
            return Err(VaultError::Failed(
                "Cannot move a folder inside itself.".into(),
            ));
        }
        let moved = self
            .index()
            .move_item(&self.root, &path, destination.as_deref(), directory)?;
        self.refresh();
        Ok(moved.skipped as u32)
    }

    pub fn attach(&self, path: String, png: Vec<u8>) -> Result<String> {
        Ok(vault::store_image(&self.root, &path, "Image", "png", &png)?)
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
        let file = vault::checked(&self.root, &vault::relative(&note, &target)?).ok()?;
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
    fn mobile_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let v = open(dir.path());
        v.create_folder("Work/Ideas".into()).unwrap();
        let note = v.create("Work/Ideas".into(), "Trip".into()).unwrap();
        let text =
            edit_field("See [[Plan]]".into(), "status".into(), Some("ready".into())).unwrap();
        v.save(note.clone(), String::new(), text).unwrap();
        v.create("".into(), "Plan".into()).unwrap();
        assert_eq!(v.backlinks("Plan.md".into())[0].path, note);
        assert_eq!(v.summary(note.clone()).unwrap(), "See [[Plan]]");
        vault::create(dir.path(), "Trips.query", br#"{"columns":["status"],"folder":"Work","filter":"status","contains":"ready","sort":"","descending":false}"#).unwrap();
        v.refresh();
        let result = v.run_query(v.queries()[0].clone(), None, false).unwrap();
        assert_eq!(result.paths, [note.clone()]);
        assert_eq!(result.cells[0], ["ready"]);
        assert!(v.relocate(note, Some("Plan.md".into()), false).is_err());
        assert!(
            v.relocate("Work".into(), Some("Work/Sub".into()), true)
                .is_err()
        );
        v.relocate("Work".into(), Some("Travel".into()), true)
            .unwrap();
        assert_eq!(
            v.backlinks("Plan.md".into())[0].path,
            "Travel/Ideas/Trip.md"
        );
        v.relocate("Travel".into(), None, true).unwrap();
        assert!(v.backlinks("Plan.md".into()).is_empty());
        assert!(
            dir.path()
                .join(".trash")
                .read_dir()
                .unwrap()
                .next()
                .is_some()
        );
    }

    #[test]
    fn secret_notes_keep_their_text_out_of_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let v = open(dir.path());
        let note = v.create("".into(), "A".into()).unwrap();
        let plain = "---\nstatus: Draft\n---\nZebra\n";
        let file = seal_note(plain.into(), "QUJDzebra".into());
        assert_eq!(
            file,
            "---\nstatus: Draft\nencrypted: true\n---\nemerald-secret:1:QUJDzebra"
        );
        v.save(note.clone(), String::new(), file.clone()).unwrap();
        assert!(v.search("zebra".into()).is_empty());
        assert_eq!(v.search("draft".into()).len(), 1);
        assert_eq!(v.summary(note).unwrap(), "Encrypted");
        // Other editors may add blank lines around the body.
        let spaced = file.replace("emerald-", "\nemerald-") + "\n";
        assert_eq!(secret_payload(spaced).unwrap(), "QUJDzebra");
        assert_eq!(secret_payload(plain.into()), None);
        assert_eq!(
            replace_body(file, note_body(plain.into())),
            "---\nstatus: Draft\nencrypted: true\n---\nZebra\n"
        );
        assert_eq!(
            seal_note("a\r\nb".into(), "QQ==".into()),
            "---\r\nencrypted: true\r\n---\r\nemerald-secret:1:QQ=="
        );
    }

    #[test]
    fn grid_preserves_alignment_and_escapes_pipes() {
        let table = edit_table(
            "| X |\n| :---: |".into(),
            vec![
                vec!["X".into(), "Y".into()],
                vec!["a|b".into(), "🟢".into()],
            ],
        )
        .unwrap();
        assert!(table.contains(":---:"));
        assert_eq!(
            block::parse(&table)[0].table.as_ref().unwrap().rows[1],
            ["a|b", "🟢"]
        );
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

    /// The text with the syntax of every block hidden.
    fn visible(text: &str) -> String {
        let mut units: Vec<_> = text.encode_utf16().map(Some).collect();
        let blocks = style_note(text.into());
        let mut start = 0;
        for b in &blocks {
            for r in &b.hidden {
                let from = start + r.start as usize;
                let to = (from + r.length as usize).min(units.len());
                units[from..to].fill(None);
            }
            start += b.length as usize + 1;
        }
        // The blocks must cover the note exactly, or every style would be shifted.
        assert_eq!(start - 1, units.len(), "{text:?}");
        String::from_utf16(&units.into_iter().flatten().collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn blocks_cover_the_note_and_hide_syntax() {
        for (raw, shown) in [
            ("", ""),
            ("\n", "\n"),
            ("## Trail 🌲 **now**\nEnd ^a1", "Trail 🌲 now\nEnd"),
            ("---\nplace: Rīga\n---\nHi", "place: Rīga\nHi"),
            ("---\nplace: Rīga\n---", "place: Rīga\n"),
            ("---\nplace: Rīga\n---\n", "place: Rīga\n"),
            ("```\nlet a = **b**\n```\nEnd", "let a = **b**\nEnd"),
            ("```", ""),
            ("```\n```", ""),
            ("```\nopen", "open"),
            ("  - [ ] 雪 [[Lake|the lake]]\n  3. c", "雪 the lake\n3. c"),
            ("| A |\n| --- |\n| b |\nEnd", "End"),
            ("![a](b.png)\n---\n> *q*", "\nq"),
        ] {
            assert_eq!(visible(raw), shown, "{raw:?}");
        }
        let table = style_note("| A | B |\n| --- | --- |\n| `x` | [[y]] |".into());
        let BlockKind::Table { rows } = &table[0].kind else {
            panic!()
        };
        assert_eq!(rows[1][0].styles[0].style, TextStyle::Code);
        assert_eq!(rows[1][1].hidden.len(), 2);
    }

    #[test]
    fn return_and_checkbox() {
        let next = |s: &str| next_marker(s.into());
        assert_eq!(next("  - [x] Pack").unwrap(), "  - [ ] ");
        assert_eq!(next("9. Walk").unwrap(), "10. ");
        assert_eq!(next("- [ ] "), None);
        assert_eq!(toggle_task("  * [ ] a [ ]".into()), "  * [x] a [ ]");
        assert_eq!(toggle_task("- [X] a".into()), "- [ ] a");
        assert_eq!(toggle_task("[ ] a".into()), "[ ] a");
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
