mod ai;
mod cli;
mod document;
mod editor;
mod glass;
mod graph;
mod inline;
mod live;
mod properties;
mod queries;
mod shell;
mod style;
mod tabs;

use editor::{Action, Editor};
use eframe::egui::*;
use emerald_core::{search, table, vault};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use style::*;
use vault::{HOME, Index, folder, title};

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "cli") {
        std::process::exit(cli::run(args));
    }
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1280., 820.])
            .with_min_inner_size([740., 480.])
            .with_title("Emerald")
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_fullsize_content_view(true)
            .with_transparent(true)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
                    .unwrap(),
            ),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Emerald",
        opts,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            glass::install(cc);
            if glass::reduce_motion() {
                cc.egui_ctx.all_styles_mut(|s| s.animation_time = 0.);
            }
            Ok(Box::new(App::new(
                &cc.egui_ctx,
                std::env::args_os().nth(1).map(PathBuf::from),
            )))
        }),
    )
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    root: PathBuf,
    current: String,
    tabs: Vec<String>,
    closed_all: bool,
    folds: BTreeMap<String, Vec<(usize, u64)>>,
    favorites: BTreeSet<String>,
    collapsed: BTreeSet<String>,
    hide_left: bool,
    solid_sidebar: bool,
    /// Follows the system when unset.
    light: Option<bool>,
    hide_right: bool,
}
fn set_theme(ctx: &Context, light: Option<bool>) {
    ctx.set_theme(light.map_or(ThemePreference::System, |light| {
        Theme::from_dark_mode(!light).into()
    }));
    glass::set_theme(light);
}
fn config() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Emerald")
}
fn default_root() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("Emerald")
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Search,
    New,
    Query,
    Folder,
    Rename,
    Delete,
    Copy,
    Reload,
    Help,
}

struct App {
    prefs: Prefs,
    persist: bool,
    idx: Index,
    scan: Option<mpsc::Receiver<Index>>,
    tree: Vec<(String, bool)>,
    backlinks: Vec<(String, String)>,
    editor: Editor,
    parked: HashMap<String, Editor>,
    original: String,
    words: usize,
    dirty: Option<Instant>,
    failed: bool,
    back: Vec<String>,
    forward: Vec<String>,
    active_query: Option<queries::Query>,
    graph: bool,
    graph_view: graph::Graph,
    live: live::Live,
    picker: Option<live::Picker>,
    ai: Option<ai::Panel>,
    dialog: Option<Dialog>,
    target: String,
    target_dir: bool,
    query: String,
    results: Vec<search::Hit>,
    choice: usize,
    first: bool,
    error: String,
    was_focused: bool,
}

impl App {
    fn new(ctx: &Context, path: Option<PathBuf>) -> Self {
        let persist = path.is_none();
        let mut prefs = if persist {
            fs::read(config().join("prefs.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Prefs>(&b).ok())
                .unwrap_or_default()
        } else {
            Prefs::default()
        };
        set_theme(ctx, prefs.light);
        let mut error = String::new();
        if let Some(p) = path {
            let p = p.canonicalize().unwrap_or(p);
            if p.is_file() {
                prefs.current = p.file_name().unwrap().to_string_lossy().into();
                prefs.root = p.parent().unwrap().to_owned();
            } else {
                prefs.root = p
            }
        } else if prefs.root.as_os_str().is_empty() {
            prefs.root = default_root();
            if !prefs.root.exists()
                && let Err(e) = vault::seed(&prefs.root)
            {
                error = format!("Could not create the starter notes. {e}");
            }
            if prefs.root.join(HOME).is_file() {
                prefs.current = HOME.into();
                prefs.favorites.insert(HOME.into());
                prefs.favorites.insert("Ideas.md".into());
                prefs.collapsed.insert("Journal".into());
                prefs.collapsed.insert("Projects".into());
            }
        }
        let mut app = Self {
            prefs,
            persist,
            idx: Index::default(),
            scan: None,
            tree: vec![],
            backlinks: vec![],
            editor: Editor::new(""),
            parked: HashMap::new(),
            original: String::new(),
            dirty: None,
            failed: false,
            words: 0,
            back: vec![],
            forward: vec![],
            active_query: None,
            graph: false,
            graph_view: graph::Graph::default(),
            live: live::Live::new(),
            picker: None,
            ai: None,
            dialog: None,
            target: String::new(),
            target_dir: false,
            query: String::new(),
            results: vec![],
            choice: 0,
            first: false,
            error,
            was_focused: true,
        };
        if let Ok(root) = app.prefs.root.canonicalize() {
            app.prefs.root = root;
        }
        app.refresh(ctx);
        app
    }
    fn persist(&mut self) {
        self.remember_folds();
        if self.persist
            && fs::create_dir_all(config()).is_ok()
            && let Ok(json) = serde_json::to_vec(&self.prefs)
        {
            let _ = vault::replace(&config().join("prefs.json"), &json, None);
        }
    }
    fn refresh(&mut self, ctx: &Context) {
        if !self.prefs.root.is_dir() {
            self.error = format!(
                "Cannot open {}. Choose a folder with ⌘ O.",
                self.prefs.root.display()
            );
            return;
        }
        let root = self.prefs.root.clone();
        let ctx = ctx.clone();
        let (send, recv) = mpsc::channel();
        self.scan = Some(recv);
        std::thread::spawn(move || {
            let _ = send.send(Index::scan(&root));
            ctx.request_repaint();
        });
    }
    fn accept_scan(&mut self) {
        let Some(idx) = self.scan.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.scan = None;
        let first_scan = self.idx.notes.is_empty();
        self.idx = idx;
        if self.idx.errors > 0 {
            self.error = format!("Skipped {} unreadable files or folders.", self.idx.errors);
        }
        let current = self.prefs.current.clone();
        if first_scan && self.dirty.is_none() {
            // The initial path is a preference, not a loaded editor to cache.
            self.prefs.current.clear();
        }
        self.prefs
            .tabs
            .retain(|p| self.idx.notes.contains_key(p) || (p == &current && self.dirty.is_some()));
        self.parked.retain(|p, _| self.idx.notes.contains_key(p));
        if self.dirty.is_none() {
            if let Some(entry) = self.idx.notes.get(&current) {
                if first_scan || self.original != entry.text {
                    self.load(current, entry.text.clone());
                }
            } else if !self.prefs.closed_all
                && let Some(path) = self
                    .prefs
                    .tabs
                    .first()
                    .or_else(|| self.idx.notes.keys().next())
            {
                self.load(path.clone(), self.idx.notes[path].text.clone());
            } else if !self.prefs.current.is_empty() || self.idx.notes.is_empty() {
                self.clear_note();
            }
        }
        self.rebuild();
        self.persist();
    }
    fn rebuild(&mut self) {
        self.tree.clear();
        let hidden = |p: &str| {
            let mut dir = folder(p);
            while !dir.is_empty() {
                if self.prefs.collapsed.contains(dir) {
                    return true;
                }
                dir = folder(dir);
            }
            false
        };
        for dir in &self.idx.folders {
            if !hidden(dir) {
                self.tree.push((dir.clone(), true));
            }
        }
        for file in self.idx.notes.keys() {
            if !hidden(file) {
                self.tree.push((file.clone(), false));
            }
        }
        self.tree.sort_by_cached_key(|(name, is_dir)| {
            let mut key = Vec::new();
            for component in name.split('/') {
                key.push((false, component.to_lowercase()));
            }
            key.last_mut().unwrap().0 = !*is_dir;
            key
        });
        self.connections();
        if self.dialog == Some(Dialog::Search) {
            self.results = self.idx.search(&self.query);
        }
    }
    fn connections(&mut self) {
        self.backlinks = self.idx.backlinks(&self.prefs.current);
        self.graph_view
            .rebuild(&self.idx, &self.prefs.current, self.graph, &self.backlinks);
    }
    fn load(&mut self, path: String, body: String) {
        self.remember_folds();
        let editor = self
            .parked
            .remove(&path)
            .filter(|e| e.markdown() == body)
            .unwrap_or_else(|| {
                let mut editor = Editor::new(&body);
                if let Some(folds) = self.prefs.folds.get(&path) {
                    editor.doc.restore_folds(folds);
                }
                editor
            });
        let mut previous = std::mem::replace(&mut self.editor, editor);
        if path != self.prefs.current && self.prefs.tabs.contains(&self.prefs.current) {
            previous.park();
            self.parked.insert(self.prefs.current.clone(), previous);
        }
        if !path.is_empty() {
            self.prefs.closed_all = false;
            if !self.prefs.tabs.contains(&path) {
                self.prefs.tabs.push(path.clone());
            }
        }
        self.prefs.current = path;
        self.words = if self.editor.source.is_some() {
            document::Document::new(&body).word_count()
        } else {
            self.editor.doc.word_count()
        };
        self.original = body;
        self.graph = false;
        self.failed = false;
        self.dirty = None;
    }
    fn clear_note(&mut self) {
        self.load(String::new(), String::new());
    }
    fn save(&mut self) -> bool {
        if self.dirty.is_none() && !self.editor.changed {
            return true;
        }
        let content = self.editor.markdown();
        if content != self.original {
            let path = &self.prefs.current;
            let result = vault::checked(&self.prefs.root, path)
                .and_then(|file| vault::replace(&file, content.as_bytes(), Some(&self.original)));
            if let Err(e) = result {
                self.error = format!("Couldn't save. {e}");
                self.failed = true;
                return false;
            }
            // A scan started before this write can still hold the previous file contents.
            if !self.idx.notes.is_empty() {
                self.scan = None;
            }
            self.idx.insert(path, content.clone());
            self.words = if self.editor.source.is_some() {
                document::Document::new(&content).word_count()
            } else {
                self.editor.doc.word_count()
            };
            self.original = content;
            self.connections();
        }
        if self.failed {
            self.error.clear();
        }
        self.failed = false;
        self.dirty = None;
        self.editor.changed = false;
        true
    }
    fn open(&mut self, path: &str, record: bool) -> bool {
        if !self.save() {
            return false;
        }
        let result = vault::checked(&self.prefs.root, path).and_then(fs::read_to_string);
        match result {
            Ok(body) => {
                self.active_query = None;
                if record && !self.prefs.current.is_empty() && path != self.prefs.current {
                    self.back.push(self.prefs.current.clone());
                    self.forward.clear();
                }
                let new = !self.idx.notes.contains_key(path);
                if self.idx.notes.get(path).is_none_or(|e| e.text != body) {
                    self.idx.insert(path, body.clone());
                }
                if path != self.prefs.current || self.original != body {
                    self.load(path.to_owned(), body);
                } else {
                    self.graph = false;
                }
                let mut dir = folder(path);
                let mut expand = new;
                while !dir.is_empty() {
                    expand |= self.prefs.collapsed.remove(dir);
                    dir = folder(dir);
                }
                if expand {
                    self.rebuild();
                } else {
                    self.connections();
                }
                true
            }
            Err(e) => {
                self.error = format!("Cannot open {path}. {e}");
                false
            }
        }
    }
    fn history(&mut self, forward: bool) {
        if self.active_query.take().is_some() {
            return;
        }
        if self.graph {
            self.toggle_graph();
            return;
        }
        let old = self.prefs.current.clone();
        let path = if forward {
            self.forward.last()
        } else {
            self.back.last()
        }
        .cloned();
        if let Some(p) = path
            && self.open(&p, false)
        {
            if forward {
                self.forward.pop();
                self.back.push(old);
            } else {
                self.back.pop();
                self.forward.push(old);
            }
        }
    }
    fn toggle_graph(&mut self) {
        if !self.idx.notes.is_empty() && self.save() {
            self.active_query = None;
            self.graph = !self.graph;
            self.connections();
        }
    }
    fn favorite(&mut self) {
        let key = &self.prefs.current;
        if !key.is_empty() && !self.prefs.favorites.remove(key) {
            self.prefs.favorites.insert(key.clone());
        }
    }
    fn pick(&mut self, ctx: &Context) {
        if !self.save() {
            return;
        }
        if let Some(root) = rfd::FileDialog::new()
            .set_title("Open a Markdown folder")
            .pick_folder()
        {
            if root == self.prefs.root {
                self.refresh(ctx);
                return;
            }
            self.persist();
            self.prefs = Prefs {
                root,
                ..Prefs::default()
            };
            self.active_query = None;
            self.parked.clear();
            self.clear_note();
            self.back.clear();
            self.forward.clear();
            self.idx = Index::default();
            self.rebuild();
            self.error.clear();
            self.refresh(ctx);
        }
    }
    fn daily(&mut self, ctx: &Context) {
        let path = chrono::Local::now()
            .format("Journal/%Y-%m-%d.md")
            .to_string();
        if self.prefs.root.join(&path).exists() {
            self.open(&path, true);
        } else {
            self.prompt(Dialog::New, &path);
            if self.submit(ctx) {
                self.dialog = None;
            }
        }
    }
    fn follow(&mut self, ctx: &Context, link: String) {
        if link.starts_with("https://") || link.starts_with("http://") {
            ctx.open_url(OpenUrl::new_tab(link));
            return;
        }
        if link.starts_with('#') && !link.starts_with("#^") {
            self.prompt(Dialog::Search, &link);
            return;
        }
        let target = vault::wiki_target(&link).replace("%20", " ");
        if !target.is_empty() {
            let Some(path) = self
                .idx
                .resolve(&self.prefs.current, &target)
                .map(str::to_owned)
            else {
                self.prompt(Dialog::New, &target);
                return;
            };
            if path != self.prefs.current && !self.open(&path, true) {
                return;
            }
        }
        if let Some((_, fragment)) = link.split('|').next().unwrap().split_once('#') {
            if self.editor.source.is_some() {
                self.editor.toggle_source();
            }
            if let Some(i) = self.editor.doc.anchor(fragment) {
                self.editor.jump_to(i);
                ctx.request_repaint();
            } else {
                self.error = format!("Could not find {fragment} in this note.");
            }
        }
    }
    fn prompt(&mut self, kind: Dialog, initial: &str) {
        self.dialog = Some(kind);
        self.first = true;
        self.choice = 0;
        self.target = if matches!(kind, Dialog::Rename | Dialog::Delete) && !initial.is_empty() {
            initial.to_owned()
        } else if matches!(kind, Dialog::New | Dialog::Folder) {
            folder(initial).into()
        } else {
            self.prefs.current.clone()
        };
        self.target_dir = self.idx.folders.contains(&self.target);
        let basename = self.target.rsplit_once('.').map_or("", |(name, _)| name);
        self.query = match kind {
            Dialog::Rename if self.target_dir => self.target.rsplit('/').next().unwrap().into(),
            Dialog::Rename => basename.into(),
            Dialog::Copy => format!("{basename} copy"),
            Dialog::New | Dialog::Folder => initial.rsplit('/').next().unwrap().into(),
            _ => initial.into(),
        };
        if !self.failed {
            self.error.clear();
        }
        if kind == Dialog::Search {
            self.results = self.idx.search(&self.query);
        }
    }
    fn submit(&mut self, ctx: &Context) -> bool {
        let Some(kind) = self.dialog else { return true };
        if kind == Dialog::Help {
            return true;
        }
        if !matches!(kind, Dialog::Copy | Dialog::Reload) && !self.save() {
            return false;
        }
        let current = self.prefs.current.clone();
        if kind == Dialog::Search
            && let Some(hit) = self.results.get(self.choice).cloned()
        {
            if !self.open(&hit.path, true) {
                return false;
            }
            // The note may have changed since the search dialog opened.
            let markdown = self.editor.markdown();
            let line = if markdown == self.original {
                self.idx.notes[&hit.path].search.matching_line(&self.query)
            } else {
                search::SearchText::new(&hit.path, &markdown).matching_line(&self.query)
            };
            if let Some(line) = line {
                if self.editor.source.is_some() {
                    self.editor.toggle_source();
                }
                if let Some(i) = self.editor.doc.block_at_line(line) {
                    self.editor.jump_to(i);
                }
            }
            return true;
        }
        if kind == Dialog::Reload {
            let Ok(file) = vault::checked(&self.prefs.root, &current) else {
                return false;
            };
            match fs::read_to_string(file) {
                Ok(body) => {
                    self.idx.insert(&current, body.clone());
                    self.load(current, body);
                    self.error.clear();
                    self.connections();
                    return true;
                }
                Err(e) => {
                    self.error = e.to_string();
                    return false;
                }
            }
        }
        let mut name = self.query.trim().to_owned();
        if matches!(kind, Dialog::New | Dialog::Folder) && !self.target.is_empty() {
            name = format!("{}/{name}", self.target);
        }
        let result = (|| -> std::io::Result<()> {
            if kind == Dialog::Query {
                self.create_query()?;
            } else if kind == Dialog::Folder {
                vault::create_folder(&self.prefs.root, &name)?;
                let mut dir = folder(&name);
                while !dir.is_empty() {
                    self.prefs.collapsed.remove(dir);
                    dir = folder(dir);
                }
            } else if matches!(kind, Dialog::Rename | Dialog::Delete) {
                let new = if kind == Dialog::Delete {
                    None
                } else if self.target_dir {
                    let name = self.query.trim();
                    if name.contains('/') {
                        return Err(std::io::Error::other(
                            "Enter a folder name without slashes.",
                        ));
                    }
                    let prefix = self.target.rsplit_once('/').map_or("", |(dir, _)| dir);
                    Some(if prefix.is_empty() {
                        name.into()
                    } else {
                        format!("{prefix}/{name}")
                    })
                } else {
                    Some(if self.idx.queries.contains(&self.target) {
                        queries::query_path(&self.query)?
                    } else {
                        vault::note_path(&self.query)?
                    })
                };
                self.move_item(new.as_deref())?;
            } else {
                let name = vault::note_path(&name)?;
                let content = if kind == Dialog::Copy {
                    self.editor.markdown()
                } else {
                    String::new()
                };
                vault::create(&self.prefs.root, &name, content.as_bytes())?;
                if kind == Dialog::Copy {
                    self.failed = false;
                    self.dirty = None;
                    self.editor.changed = false;
                    self.error.clear();
                }
                if !self.open(&name, true) {
                    return Err(std::io::Error::other(self.error.clone()));
                }
            }
            if kind == Dialog::Folder || self.scan.is_some() {
                self.refresh(ctx);
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.error = e.to_string();
            return false;
        }
        true
    }

    fn move_item(&mut self, new: Option<&str>) -> std::io::Result<()> {
        let old = self.target.clone();
        if new == Some(&old) {
            return Ok(());
        }
        vault::move_item(&self.prefs.root, &old, new, self.target_dir)?;
        let prefix = format!("{old}/");
        let matches = |p: &str| p == old || (self.target_dir && p.starts_with(&prefix));
        let renamed = |p: &str, name: &str| format!("{name}{}", &p[old.len()..]);
        let active = matches(&self.prefs.current);
        for path in self.idx.queries.clone().into_iter().filter(|p| matches(p)) {
            self.idx.queries.remove(&path);
            if let Some(name) = new {
                self.idx.queries.insert(renamed(&path, name));
            }
            if let Some(q) = &mut self.active_query
                && q.path == path
            {
                if let Some(name) = new {
                    q.path = renamed(&path, name);
                } else {
                    self.active_query = None;
                }
            }
        }
        if self.target_dir {
            for dir in self.idx.folders.clone().into_iter().filter(|p| matches(p)) {
                self.idx.folders.remove(&dir);
                let collapsed = self.prefs.collapsed.remove(&dir);
                if let Some(name) = new {
                    let dest = renamed(&dir, name);
                    if collapsed {
                        self.prefs.collapsed.insert(dest.clone());
                    }
                    self.idx.folders.insert(dest);
                }
            }
        }
        let paths: Vec<_> = self
            .idx
            .notes
            .keys()
            .filter(|p| matches(p))
            .cloned()
            .collect();
        for path in paths {
            let favorite = self.prefs.favorites.remove(&path);
            let folds = self.prefs.folds.remove(&path);
            let editor = self.parked.remove(&path);
            if let Some(name) = new {
                let dest = renamed(&path, name);
                let body = std::mem::take(&mut self.idx.notes.get_mut(&path).unwrap().text);
                self.idx.insert(&dest, body);
                if favorite {
                    self.prefs.favorites.insert(dest.clone());
                }
                if let Some(folds) = folds {
                    self.prefs.folds.insert(dest.clone(), folds);
                }
                if let Some(editor) = editor {
                    self.parked.insert(dest, editor);
                }
            }
            self.idx.remove(&path);
        }
        for list in [&mut self.back, &mut self.forward, &mut self.prefs.tabs] {
            list.retain_mut(|p| {
                if !matches(p) {
                    return true;
                }
                if let Some(name) = new {
                    *p = renamed(p, name);
                    true
                } else {
                    // Leave the active tab for forget_tab to select its neighbor.
                    *p == self.prefs.current
                }
            });
        }
        if active {
            if let Some(name) = new {
                self.prefs.current = renamed(&self.prefs.current, name);
            } else {
                self.forget_tab(&self.prefs.current.clone());
                if self.prefs.current.is_empty()
                    && let Some(next) = self.idx.notes.keys().next().cloned()
                {
                    self.open(&next, false);
                }
            }
        }
        self.rebuild();
        Ok(())
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() || self.ai.is_some() || self.picker.is_some() {
            return;
        }
        let cmd = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if self.tab_shortcuts(ctx) {
            return;
        }
        if !self.graph
            && self.active_query.is_none()
            && self.editor.source.is_none()
            && !self.prefs.current.is_empty()
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::ALT, Key::F))
        {
            self.editor.toggle_fold(self.editor.caret.0);
        } else if cmd(Key::Comma) {
            self.ai = Some(ai::Panel::settings());
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N)) {
            self.prompt(Dialog::Folder, "");
        } else if cmd(Key::N) {
            self.prompt(Dialog::New, "")
        } else if cmd(Key::K) || cmd(Key::P) || cmd(Key::F) {
            self.prompt(Dialog::Search, "")
        } else if cmd(Key::O) {
            self.pick(ctx)
        } else if cmd(Key::S) {
            self.save();
        } else if cmd(Key::OpenBracket) {
            self.history(false)
        } else if cmd(Key::CloseBracket) {
            self.history(true)
        } else if cmd(Key::D) {
            self.favorite()
        } else if cmd(Key::G) {
            self.toggle_graph()
        } else if cmd(Key::T) {
            self.daily(ctx)
        } else if cmd(Key::R) {
            if self.save() {
                self.refresh(ctx)
            }
        } else if !self.prefs.current.is_empty() && !self.graph && self.active_query.is_none() {
            if cmd(Key::Slash) {
                self.editor.toggle_source();
            } else if self.editor.source.is_none() {
                let zoom =
                    |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::ALT, k));
                if zoom(Key::ArrowRight) {
                    ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
                    self.editor.zoom_at_caret();
                } else if zoom(Key::ArrowLeft) {
                    self.editor.zoom_out();
                } else if ctx
                    .input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
                {
                    self.editor.undo(true)
                } else if cmd(Key::Z) {
                    self.editor.undo(false)
                }
            }
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        color::set(ctx.theme());
        self.accept_scan();
        let focused = ctx.input(|i| i.focused);
        if focused && !self.was_focused && self.dirty.is_none() {
            self.refresh(ctx);
        }
        self.was_focused = focused;
        self.shortcuts(ctx);
        self.shell(ctx);
        // Hidden in the window itself, but macOS shows it in Mission Control and the Window menu.
        let name = match self.prefs.current.as_str() {
            "" => "Emerald",
            path => title(path),
        };
        if ctx.input(|i| i.viewport().title.as_deref() != Some(name)) {
            ctx.send_viewport_cmd(ViewportCommand::Title(name.to_owned()));
        }
        if std::mem::take(&mut self.editor.changed) {
            self.dirty = Some(Instant::now());
            self.failed = false;
        }
        let close = ctx.input(|i| i.viewport().close_requested());
        if let Some(t) = self.dirty {
            let delay = Duration::from_millis(330).saturating_sub(t.elapsed());
            if close || ((!focused || delay.is_zero()) && !self.failed) {
                if !self.save() && close {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                }
                ctx.request_repaint();
            } else if !self.failed {
                ctx.request_repaint_after(delay);
            }
        }
        if close {
            self.persist();
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if !self.save() {
            let name = chrono::Local::now()
                .format("Recovered-%Y%m%d-%H%M%S-%f.md")
                .to_string();
            let _ = vault::create(&config(), &name, self.editor.markdown().as_bytes());
        }
        self.persist();
    }
}

#[cfg(test)]
mod tests;
