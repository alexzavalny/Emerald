use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
use tempfile::NamedTempFile;

pub const HOME: &str = "Welcome to Emerald.md";

pub fn title(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .rsplit_once('.')
        .map_or(path, |(s, _)| s)
}
pub fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(s, _)| s)
}

/// Undoes the escapes Emerald writes in Markdown link targets.
pub fn unescape(target: &str) -> String {
    target
        .replace("%20", " ")
        .replace("%28", "(")
        .replace("%29", ")")
}

/// The vault path of a file linked from a note. Web addresses and paths outside the vault have none.
pub fn relative(note: &str, target: &str) -> Option<String> {
    if target.is_empty() || target.starts_with('/') || target.contains(':') {
        return None;
    }
    let target = unescape(target);
    let mut parts: Vec<_> = folder(note).split('/').filter(|p| !p.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

pub fn note_path(name: &str) -> io::Result<String> {
    let name = name.trim();
    let name = name.strip_suffix(".md").unwrap_or(name);
    validate(name)?;
    Ok(format!("{name}.md"))
}

fn validate(path: &str) -> io::Result<()> {
    if path.split('/').any(|p| {
        p.trim().is_empty() || p.starts_with('.') || p.contains(['\\', ':', '\0', '\n', '\r'])
    }) || !Path::new(path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(io::Error::other(
            "Use a name inside this vault, without hidden folders or ..",
        ));
    }
    Ok(())
}

pub fn checked(root: &Path, path: &str) -> io::Result<PathBuf> {
    validate(path)?;
    let mut dest = root.to_path_buf();
    for part in path.split('/') {
        dest.push(part);
        if dest.is_symlink() {
            return Err(io::Error::other(
                "Cannot follow symbolic links inside a vault",
            ));
        }
    }
    Ok(dest)
}

pub fn create_folder(root: &Path, name: &str) -> io::Result<()> {
    fs::create_dir_all(checked(root, name)?)
}

pub fn create(root: &Path, path: &str, data: &[u8]) -> io::Result<()> {
    let file = checked(root, path)?;
    let parent = file.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(data)?;
    tmp.persist_noclobber(&file)?;
    Ok(())
}

pub fn store_image(
    root: &Path,
    note: &str,
    stem: &str,
    ext: &str,
    bytes: &[u8],
) -> io::Result<String> {
    let safe = stem.replace(
        |c: char| !c.is_alphanumeric() && !matches!(c, ' ' | '-' | '_' | '.'),
        "-",
    );
    let name = safe.trim_matches([' ', '.', '-']);
    let name = if name.is_empty() { "Image" } else { name };
    let dir = checked(root, note)?;
    let parent = dir.parent().unwrap();
    let mut suffix = String::new();
    for n in 2.. {
        let relative = format!("Assets/{name}{suffix}.{ext}");
        match create(parent, &relative, bytes) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let file = checked(parent, &relative)?;
                let meta = fs::metadata(&file)?;
                if !meta.is_file() || meta.len() != bytes.len() as u64 || fs::read(file)? != bytes {
                    suffix = format!("-{n}");
                    continue;
                }
            }
            Err(e) => return Err(e),
        }
        return Ok(format!("![{name}]({})", relative.replace(' ', "%20")));
    }
    unreachable!()
}

pub fn replace(file: &Path, bytes: &[u8], original: Option<&str>) -> io::Result<()> {
    let parent = file.parent().unwrap();
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    if let Some(original) = original {
        tmp.as_file()
            .set_permissions(fs::metadata(file)?.permissions())?;
        if fs::read(file)? != original.as_bytes() {
            return Err(io::Error::other(
                "File changed on disk. Save a copy or reload from disk.",
            ));
        }
    }
    tmp.persist(file)?;
    Ok(())
}

// Move within the vault without overwriting an existing note, even on a case-insensitive disk.
pub fn move_item(root: &Path, old: &str, new: Option<&str>, is_dir: bool) -> io::Result<()> {
    let src = checked(root, old)?;
    if src.metadata()?.is_dir() != is_dir {
        return Err(io::Error::other("The item has changed on disk."));
    }
    let dst = if let Some(new) = new {
        checked(root, new)?
    } else {
        let trash = root.join(".trash");
        if trash.is_symlink() {
            return Err(io::Error::other("Unsafe trash directory"));
        }
        trash.join(format!(
            "{}-{}",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%f"),
            src.file_name().unwrap().to_string_lossy()
        ))
    };
    fs::create_dir_all(dst.parent().unwrap())?;
    if is_dir {
        if dst.try_exists()? || dst.is_symlink() {
            return Err(io::Error::other("That name is already in use."));
        }
        return fs::rename(src, dst);
    }
    fs::hard_link(&src, &dst)?;
    if let Err(e) = fs::remove_file(src) {
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    Ok(())
}

pub fn seed(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;
    create(
        root,
        "Assets/Alpine.png",
        include_bytes!("../../../assets/Alpine.png"),
    )?;
    for (path, body) in [
        (HOME, include_str!("../../../assets/welcome.md")),
        (
            "Notes/Block shortcuts.md",
            include_str!("../../../assets/shortcuts.md"),
        ),
        (
            "Notes/Linked thinking.md",
            "## A trail of ideas\nFollow a link to read a related note. Backlinks show which notes led here.\n\n## Try it\nType two opening brackets, then choose a note. You can also give a link an alias, like [[Welcome to Emerald|home]].\n\n#writing #ideas\n",
        ),
        (
            "Notes/Reading list.md",
            "## On the shelf\n- [ ] A Field Guide to Getting Lost — Rebecca Solnit\n- [ ] The Creative Act — Rick Rubin\n- [x] A Room of One’s Own — Virginia Woolf\n\n#books\n",
        ),
        (
            "Projects/Weekend hike.md",
            "## Alpine lake trail\nLeave before sunrise. Pack a thermos, a map and a pencil for [[Field notes]].\n\n## Checklist\n- [x] Check the weather\n- [ ] Download the trail map\n- [ ] Charge the camera\n\n#outdoors\n",
        ),
        (
            "Projects/Studio refresh.md",
            "## A quieter desk\n- Move the desk closer to the window\n- Put the [[Reading list]] on the shelf\n- [ ] Find a warm reading light\n\n#home\n",
        ),
        (
            "Journal/Field notes.md",
            "## At the lake\nThe last patch of light slipped behind the ridge. For a moment the lake was the only bright part of the valley.\n\nThe cover in [[Welcome to Emerald]] reminds me of this place.\n\n#outdoors #journal\n",
        ),
        (
            "Journal/Weekly review.md",
            "## Looking back\n- What gave me energy?\n- What can I let go of?\n\n## Next week\n- [ ] Make a plan for the [[Weekend hike]]\n- [ ] Try the checklist in [[Welcome to Emerald]]\n\n#journal\n",
        ),
        (
            "Ideas.md",
            "## Seeds\n- A small atlas of places to sit and think\n- A photo essay about the [[Weekend hike]]\n- A shelf of books about walking\n\n#ideas\n",
        ),
    ] {
        create(root, path, body.as_bytes())?;
    }
    Ok(())
}

#[derive(Default)]
pub struct Index {
    pub notes: BTreeMap<String, Entry>,
    pub queries: BTreeSet<String>,
    pub images: BTreeSet<String>,
    pub folders: BTreeSet<String>,
    pub errors: usize,
    pub(crate) names: HashMap<String, Vec<String>>,
}

pub struct Entry {
    pub properties: crate::properties::Properties,
    pub text: String,
    pub search: crate::search::SearchText,
    pub links: Vec<(String, String)>,
}

/// The formats Emerald can show.
pub fn is_image(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        ["png", "jpg", "jpeg", "webp"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    })
}

pub fn wiki_target(link: &str) -> &str {
    let link = link.split_once("\\|").map_or(link, |(target, _)| target);
    link.split(['|', '#']).next().unwrap_or("").trim()
}

impl Index {
    pub fn scan(root: &Path) -> Self {
        let mut idx = Self::default();
        idx.read_dir(root, "");
        idx
    }
    fn read_dir(&mut self, root: &Path, dir: &str) {
        let Ok(entries) = fs::read_dir(root.join(dir)) else {
            self.errors += 1;
            return;
        };
        for result in entries {
            let Ok(item) = result else {
                self.errors += 1;
                continue;
            };
            let Ok(kind) = item.file_type() else {
                self.errors += 1;
                continue;
            };
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            if kind.is_dir() {
                self.folders.insert(path.clone());
                self.read_dir(root, &path);
            } else if kind.is_file() && path.ends_with(".query") {
                self.queries.insert(path);
            } else if kind.is_file() && is_image(&path) {
                self.images.insert(path);
            } else if kind.is_file() && path.to_ascii_lowercase().ends_with(".md") {
                match fs::read_to_string(item.path()) {
                    Ok(body) => self.insert(&path, body),
                    Err(_) => self.errors += 1,
                }
            }
        }
    }
    fn add_folders(&mut self, path: &str) {
        let mut dir = folder(path);
        while !dir.is_empty() {
            self.folders.insert(dir.into());
            dir = folder(dir);
        }
    }
    pub fn insert_image(&mut self, path: String) {
        self.add_folders(&path);
        self.images.insert(path);
    }
    pub fn insert(&mut self, path: &str, text: String) {
        if !self.notes.contains_key(path) {
            self.names
                .entry(title(path).to_lowercase())
                .or_default()
                .push(path.into());
            self.add_folders(path);
        }
        let mut links = Vec::new();
        let mut code = false;
        for line in text.lines() {
            if line.trim_start().starts_with("```") {
                code = !code;
                continue;
            }
            if code {
                continue;
            }
            for part in line.split("[[").skip(1) {
                if let Some((link, _)) = part.split_once("]]") {
                    let target = wiki_target(link);
                    if !target.is_empty() {
                        links.push((target.to_owned(), line.chars().take(180).collect()));
                    }
                }
            }
        }
        let (properties, body) = crate::properties::Properties::split(&text);
        // Random letters would match short searches.
        let readable = if crate::properties::secret_payload(&text).is_some() {
            &text[..text.len() - body.len()]
        } else {
            &text
        };
        self.notes.insert(
            path.into(),
            Entry {
                properties,
                search: crate::search::SearchText::new(path, readable),
                text,
                links,
            },
        );
    }
    pub fn remove(&mut self, path: &str) {
        self.notes.remove(path);
        if let Some(paths) = self.names.get_mut(&title(path).to_lowercase()) {
            paths.retain(|p| p != path);
        }
    }
    pub fn resolve(&self, from: &str, link: &str) -> Option<&str> {
        let link = wiki_target(link);
        let link = link.strip_suffix(".md").unwrap_or(link);
        let options = self.names.get(&link.rsplit('/').next()?.to_lowercase())?;
        let dir = if link.contains('/') {
            folder(link)
        } else {
            folder(from)
        };
        options
            .iter()
            .find(|p| folder(p).eq_ignore_ascii_case(dir))
            .or_else(|| {
                if link.contains('/') {
                    None
                } else {
                    options.iter().min()
                }
            })
            .map(String::as_str)
    }
    pub fn link_name<'a>(&self, path: &'a str) -> &'a str {
        if self
            .names
            .get(&title(path).to_lowercase())
            .is_some_and(|x| x.len() > 1)
        {
            &path[..path.len() - 3]
        } else {
            title(path)
        }
    }
    pub fn backlinks(&self, current: &str) -> Vec<(String, String)> {
        self.notes
            .iter()
            .filter(|(p, _)| *p != current)
            .filter_map(|(p, e)| {
                e.links
                    .iter()
                    .find(|(target, _)| self.resolve(p, target) == Some(current))
                    .map(|(_, line)| (p.clone(), line.clone()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_storage() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        assert!(create(r, "../outside.md", b"").is_err());
        create(r, "A/B.md", "Привет".as_bytes()).unwrap();
        assert!(create(r, "A/B.md", b"").is_err());
        let file = r.join("A/B.md");
        assert!(replace(&file, b"wrong", Some("stale")).is_err());
        replace(&file, b"right", Some("Привет")).unwrap();
        create(r, "C.md", b"keep").unwrap();
        assert!(move_item(r, "A/B.md", Some("C.md"), false).is_err());
        move_item(r, "A/B.md", Some("D.md"), false).unwrap();
        move_item(r, "D.md", None, false).unwrap();
        assert_eq!(Index::scan(r).notes.len(), 1);
        assert_eq!(fs::read_to_string(r.join("C.md")).unwrap(), "keep");
        assert_eq!(
            fs::read_to_string(
                fs::read_dir(r.join(".trash"))
                    .unwrap()
                    .next()
                    .unwrap()
                    .unwrap()
                    .path()
            )
            .unwrap(),
            "right"
        );
    }
    #[test]
    fn matching() {
        let mut i = Index::default();
        i.insert("A/Note.md", "Дневник #idea".into());
        i.insert("B/Note.md", "".into());
        i.insert("A/Two.md", "[[note|one]] [[B/Note#abc]]".into());
        assert_eq!(i.resolve("A/Two.md", "note"), Some("A/Note.md"));
        assert_eq!(i.backlinks("B/Note.md").len(), 1);
        for query in ["днЕВ", "#idea"] {
            let hits = i.search(query);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].path, "A/Note.md");
        }
    }
}
