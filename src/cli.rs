use super::*;
use properties::Properties;
use std::io::{Read, Write};
use std::path::Path;

const HELP: &str = "\
Read and edit the notes in your Emerald vault.

Usage: emerald [--vault DIR] COMMAND

  list [FOLDER]           Print note paths
  search WORDS...         Print matching notes as PATH<tab>PREVIEW, best first (up to 50)
  read NOTE               Print a note's Markdown
  links NOTE              Print links from (->) and to (<-) a note
  create NOTE [TEXT]      Create a note. Fails if it exists
  append NOTE TEXT        Add text on a new line at the end
  edit NOTE OLD NEW       Replace OLD, which must occur exactly once
  set NOTE KEY [VALUE]    Set a property, or remove it when VALUE is omitted
  move NOTE NEW_PATH      Rename or move a note. Links to it are not updated
  trash NOTE              Move a note to the vault's .trash folder

NOTE is a path in the vault or a unique title. The .md ending is optional.
Pass - as TEXT, OLD, NEW or VALUE to read it from standard input.
Without --vault, commands use the vault last opened in the app.
Exit status: 0 done, 1 failed (reason on standard error).";

pub fn run(args: impl Iterator<Item = std::ffi::OsString>) -> i32 {
    let args: Vec<_> = args.map(|a| a.to_string_lossy().into_owned()).collect();
    match execute(&args, &mut std::io::stdin()) {
        Ok(out) => {
            // The reader may close early, as in `emerald list | head`.
            let _ = std::io::stdout().write_all(out.as_bytes());
            0
        }
        Err(e) => {
            eprintln!("emerald: {e}");
            1
        }
    }
}

fn find(idx: &Index, name: &str) -> Result<String, String> {
    let name = name.trim();
    let with_ext = format!("{name}.md");
    if let Some(path) = [name, &with_ext]
        .into_iter()
        .find(|p| idx.notes.contains_key(*p))
    {
        return Ok(path.into());
    }
    let wanted = name.strip_suffix(".md").unwrap_or(name).to_lowercase();
    let matches: Vec<_> = idx
        .notes
        .keys()
        .filter(|p| title(p).to_lowercase() == wanted)
        .map(String::as_str)
        .collect();
    match matches[..] {
        [path] => Ok(path.into()),
        [] => Err(format!("No note named \"{name}\". Try: emerald search")),
        _ => Err(format!(
            "Several notes are named \"{name}\". Use a path:\n{}",
            matches.join("\n")
        )),
    }
}

fn execute(args: &[String], stdin: &mut dyn Read) -> Result<String, String> {
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut root = None;
    if args.first() == Some(&"--vault") {
        root = Some(PathBuf::from(*args.get(1).ok_or("--vault needs a folder")?));
        args.drain(..2);
    }
    if matches!(args[..], [] | ["help" | "--help" | "-h", ..]) || args.get(1) == Some(&"--help") {
        return Ok(format!("{HELP}\n"));
    }
    let valid = match args[0] {
        "list" => args.len() <= 2,
        "search" => args.len() >= 2,
        "read" | "links" | "trash" => args.len() == 2,
        "create" => matches!(args.len(), 2 | 3),
        "append" | "move" => args.len() == 3,
        "edit" => args.len() == 4,
        "set" => matches!(args.len(), 3 | 4),
        other => return Err(format!("Unknown command \"{other}\". Try: emerald --help")),
    };
    if !valid {
        return Err(format!(
            "Wrong number of arguments for {}. Quote text with spaces. Try: emerald --help",
            args[0]
        ));
    }
    let root = root.unwrap_or_else(saved_root);
    let root = root
        .canonicalize()
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| format!("No vault at {}. Pass --vault DIR", root.display()))?;

    let mut input = None;
    if matches!(args[0], "create" | "append" | "edit" | "set")
        && let Some(i) = args.iter().skip(2).position(|a| *a == "-")
    {
        let mut s = String::new();
        stdin.read_to_string(&mut s).map_err(|e| e.to_string())?;
        input = Some((i + 2, s));
    }
    if let Some((i, s)) = &input {
        if args.iter().skip(i + 1).any(|a| *a == "-") {
            return Err("Only one argument can come from standard input".into());
        }
        args[*i] = s;
    }
    let idx = Index::scan(&root);
    if idx.errors > 0 {
        eprintln!(
            "emerald: Skipped {} unreadable files or folders",
            idx.errors
        );
    }
    command(&root, &idx, &args).map_err(|e| e.to_string())
}

fn saved_root() -> PathBuf {
    fs::read(config().join("prefs.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Prefs>(&b).ok())
        .map(|p| p.root)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(default_root)
}

fn command(root: &Path, idx: &Index, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = String::new();
    match *args {
        ["list", ref dir @ ..] => {
            let dir = dir.first().map_or("", |d| d.trim_end_matches('/'));
            if !dir.is_empty() && !idx.folders.contains(dir) {
                return Err(format!("No folder named \"{dir}\"").into());
            }
            let prefix = format!("{dir}/");
            for path in idx.notes.keys() {
                if dir.is_empty() || path.starts_with(&prefix) {
                    out += &format!("{path}\n");
                }
            }
        }
        ["search", ref words @ ..] => {
            let query = words.join(" ");
            if query.trim().is_empty() {
                return Err("Enter words to search for".into());
            }
            for hit in idx.search(&query).iter().take(50) {
                let preview = hit.preview(&idx.notes[&hit.path]);
                out += &format!("{}\t{}\n", hit.path, preview.trim());
            }
        }
        ["create", name, ref text @ ..] => {
            let path = vault::note_path(name)?;
            let text = text.first().copied().unwrap_or("");
            vault::create(root, &path, text.as_bytes())
                .map_err(|e| format!("Cannot create {path}. {e}"))?;
            out = format!("{path}\n");
        }
        [cmd, name, ref rest @ ..] => {
            let path = find(idx, name)?;
            let entry = &idx.notes[&path];
            let old = entry.text.as_str();
            let crlf = old.contains("\r\n");
            let endings = |s: &str| {
                let s = s.replace("\r\n", "\n");
                if crlf { s.replace('\n', "\r\n") } else { s }
            };
            let new = match (cmd, rest) {
                ("read", _) => return Ok(old.into()),
                ("links", _) => {
                    let mut seen = BTreeSet::new();
                    for (target, _) in &entry.links {
                        if seen.insert(target) {
                            out += &match idx.resolve(&path, target) {
                                Some(p) => format!("-> {p}\n"),
                                None => format!("-> {target} (missing)\n"),
                            };
                        }
                    }
                    for (from, line) in idx.backlinks(&path) {
                        out += &format!("<- {from}\t{}\n", line.trim());
                    }
                    return Ok(out);
                }
                ("trash", _) => {
                    vault::move_item(root, &path, None, false)?;
                    return Ok(format!("{path}\n"));
                }
                ("move", [to]) => {
                    let to = vault::note_path(to)?;
                    vault::move_item(root, &path, Some(&to), false)
                        .map_err(|e| format!("Cannot move to {to}. {e}"))?;
                    return Ok(format!("{to}\n"));
                }
                ("append", [text]) => {
                    let gap = if old.is_empty() || old.ends_with('\n') {
                        ""
                    } else {
                        "\n"
                    };
                    format!("{old}{}", endings(&format!("{gap}{text}")))
                }
                ("edit", [from, to]) => {
                    let from = endings(from);
                    match if from.is_empty() {
                        0
                    } else {
                        old.matches(&from).count()
                    } {
                        1 => old.replacen(&from, &endings(to), 1),
                        n => {
                            return Err(format!(
                                "OLD occurs {n} times in {path}. It must occur once"
                            )
                            .into());
                        }
                    }
                }
                ("set", [key, value @ ..]) => {
                    let value = value.first().map(|v| v.trim_end_matches(['\n', '\r']));
                    let (mut props, body) = Properties::split(old);
                    if props.locked {
                        return Err(
                            format!("{path} has complex properties. Use emerald edit").into()
                        );
                    }
                    if !properties::valid_key(key)
                        || value.is_some_and(|v| v.contains(['\n', '\r']))
                    {
                        return Err("Use a plain property name and a single-line value".into());
                    }
                    props.set(key, value, crlf);
                    props.join(body, crlf)
                }
                _ => unreachable!("argument counts are checked in execute"),
            };
            // Fails instead of overwriting if the app saved this note in the meantime.
            vault::replace(&vault::checked(root, &path)?, new.as_bytes(), Some(old))?;
            out = format!("{path}\n");
        }
        _ => unreachable!("argument counts are checked in execute"),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli(root: &Path, args: &[&str], stdin: &str) -> Result<String, String> {
        let mut all = vec!["--vault".to_owned(), root.to_str().unwrap().into()];
        all.extend(args.iter().map(|s| s.to_string()));
        execute(&all, &mut stdin.as_bytes())
    }

    #[test]
    fn agent_workflow() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        let read = |p: &str| fs::read_to_string(r.join(p)).unwrap();
        assert!(cli(r, &[], "").unwrap().contains("Usage"));
        cli(
            r,
            &["create", "Work/Plan", "-"],
            "See [[Ideas]] and [[Gone]]",
        )
        .unwrap();
        assert!(cli(r, &["create", "Work/Plan", "x"], "").is_err());
        assert!(cli(r, &["create", "../Out", "x"], "").is_err());
        cli(r, &["create", "Ideas"], "").unwrap();
        assert_eq!(cli(r, &["list", "Work/"], "").unwrap(), "Work/Plan.md\n");
        assert!(
            cli(r, &["search", "ideas"], "")
                .unwrap()
                .contains("Work/Plan.md\tSee")
        );
        assert_eq!(
            cli(r, &["links", "plan"], "").unwrap(),
            "-> Ideas.md\n-> Gone (missing)\n"
        );
        assert!(
            cli(r, &["links", "Ideas"], "")
                .unwrap()
                .starts_with("<- Work/Plan.md\t")
        );

        cli(r, &["append", "plan", "- a\n- a"], "").unwrap();
        assert!(cli(r, &["edit", "plan", "- a", "b"], "").is_err());
        assert!(cli(r, &["edit", "plan", "", "b"], "").is_err());
        cli(r, &["edit", "plan", "- a\n- a", "- b"], "").unwrap();
        cli(r, &["set", "plan", "status", "Draft"], "").unwrap();
        assert_eq!(
            read("Work/Plan.md"),
            "---\nstatus: \"Draft\"\n---\nSee [[Ideas]] and [[Gone]]\n- b"
        );
        cli(r, &["set", "plan", "status"], "").unwrap();
        assert_eq!(
            cli(r, &["read", "plan"], "").unwrap(),
            "See [[Ideas]] and [[Gone]]\n- b"
        );
        assert!(cli(r, &["set", "plan", "status", "a\nb"], "").is_err());

        cli(r, &["create", "Home/Plan"], "").unwrap();
        assert!(
            cli(r, &["read", "plan"], "")
                .unwrap_err()
                .contains("Home/Plan.md")
        );
        assert!(cli(r, &["move", "Home/Plan", "Work/Plan"], "").is_err());
        cli(r, &["move", "Home/Plan", "Home/Chores"], "").unwrap();
        cli(r, &["trash", "chores"], "").unwrap();
        assert!(cli(r, &["read", "chores"], "").is_err());
        assert_eq!(fs::read_dir(r.join(".trash")).unwrap().count(), 1);
    }

    #[test]
    fn edits_keep_crlf() {
        let tmp = tempfile::tempdir().unwrap();
        vault::create(tmp.path(), "A.md", b"one\r\ntwo").unwrap();
        cli(tmp.path(), &["append", "A", "three\nfour"], "").unwrap();
        cli(tmp.path(), &["edit", "A", "two\nthree", "2\n3"], "").unwrap();
        assert_eq!(
            fs::read(tmp.path().join("A.md")).unwrap(),
            b"one\r\n2\r\n3\r\nfour"
        );
    }
}
