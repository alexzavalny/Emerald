mod ai;
mod document;
mod editor;
mod graph;
mod inline;
mod shell;
mod style;
mod table;
mod vault;

use editor::{Action, Editor};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use style::*;
use vault::{HOME, Index, folder, title};

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1280., 820.])
            .with_min_inner_size([740., 480.])
            .with_title("Emerald")
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_fullsize_content_view(true)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap(),
            ),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Emerald",
        opts,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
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
    favorites: BTreeSet<String>,
    collapsed: BTreeSet<String>,
    hide_left: bool,
    hide_right: bool,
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
    original: String,
    words: usize,
    dirty: Option<Instant>,
    failed: bool,
    back: Vec<String>,
    forward: Vec<String>,
    graph: bool,
    graph_view: graph::Graph,
    ai: Option<ai::Panel>,
    dialog: Option<Dialog>,
    query: String,
    results: Vec<String>,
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
            original: String::new(),
            dirty: None,
            failed: false,
            words: 0,
            back: vec![],
            forward: vec![],
            graph: false,
            graph_view: graph::Graph::default(),
            ai: None,
            dialog: None,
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
    fn persist(&self) {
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
        self.idx = idx;
        if self.idx.errors > 0 {
            self.error = format!("Skipped {} unreadable files or folders.", self.idx.errors);
        }
        let current = self.prefs.current.clone();
        if self.dirty.is_none() {
            if let Some(entry) = self.idx.notes.get(&current) {
                if self.original != entry.text || self.original.is_empty() {
                    self.load(current, entry.text.clone());
                }
            } else if let Some(path) = self.idx.notes.keys().next() {
                self.load(path.clone(), self.idx.notes[path].text.clone());
            } else {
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
        self.prefs.current = path;
        self.editor = Editor::new(&body);
        self.words = self.editor.doc.word_count();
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
                if record && !self.prefs.current.is_empty() && path != self.prefs.current {
                    self.back.push(self.prefs.current.clone());
                    self.forward.clear();
                }
                let new = !self.idx.notes.contains_key(path);
                if self.idx.notes.get(path).is_none_or(|e| e.text != body) {
                    self.idx.insert(path, body.clone());
                }
                self.load(path.to_owned(), body);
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
        if self.save() {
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
            if let Some(i) = self.editor.doc.anchor(fragment) {
                self.editor.jump = Some(i);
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
        let basename = self
            .prefs
            .current
            .rsplit_once('.')
            .map_or("", |(name, _)| name);
        self.query = match kind {
            Dialog::Rename => basename.into(),
            Dialog::Copy => format!("{basename} copy"),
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
            && let Some(path) = self.results.get(self.choice).cloned()
        {
            if !self.open(&path, true) {
                return false;
            }
            let query = self.query.trim().to_lowercase();
            if !query.is_empty() && !path.to_lowercase().contains(&query) {
                self.editor.jump = self
                    .editor
                    .doc
                    .blocks
                    .iter()
                    .position(|b| b.text.to_lowercase().contains(&query));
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
        let result = (|| -> std::io::Result<()> {
            if kind == Dialog::Folder {
                vault::create_folder(&self.prefs.root, self.query.trim())?;
            } else if kind == Dialog::Delete {
                vault::move_note(&self.prefs.root, &current, None)?;
                self.idx.remove(&current);
                self.prefs.favorites.remove(&current);
                self.back.retain(|p| p != &current);
                self.forward.clear();
                self.clear_note();
                if let Some(next) = self
                    .back
                    .pop()
                    .or_else(|| self.idx.notes.keys().next().cloned())
                {
                    self.open(&next, false);
                }
                self.rebuild();
            } else {
                let name = vault::note_path(&self.query)?;
                if kind == Dialog::Rename {
                    if name == current {
                        return Ok(());
                    }
                    vault::move_note(&self.prefs.root, &current, Some(&name))?;
                    self.idx.remove(&current);
                    if self.prefs.favorites.remove(&current) {
                        self.prefs.favorites.insert(name.clone());
                    }
                    for p in self.back.iter_mut().chain(&mut self.forward) {
                        if p == &current {
                            *p = name.clone()
                        }
                    }
                } else {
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
                }
                if !self.open(&name, kind != Dialog::Rename) {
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

    fn shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() || self.ai.is_some() {
            return;
        }
        let cmd = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if cmd(Key::Comma) {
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
        } else if !self.prefs.current.is_empty() && !self.graph {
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
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.accept_scan();
        let focused = ctx.input(|i| i.focused);
        if focused && !self.was_focused && self.dirty.is_none() {
            self.refresh(ctx);
        }
        self.was_focused = focused;
        self.shortcuts(ctx);
        self.shell(ctx);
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
