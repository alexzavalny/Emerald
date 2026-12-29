mod grid;
use crate::live::{LiveBlockRef, Provider};

use crate::{
    document::*,
    inline::{Inline, typography},
    style::*,
    table::Table,
    vault::{self, Index},
};
use eframe::egui::{
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    *,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read},
    ops::Range,
    path::Path,
};

pub enum Action {
    PickLive(usize, Provider),
    MovieSettings,
    Generate(usize),
    Link(String),
    Rename,
    PickImage(Range<usize>),
}
const LIVE_PROVIDERS: &[(&str, Provider, &str)] = &[
    ("IMDb", Provider::Imdb, "image"),
    ("FIDE", Provider::Fide, "♞"),
    ("Chess results", Provider::ChessResults, "♜"),
];
type Suggestion = (String, String, String);
pub struct Editor {
    pub doc: Document,
    property_draft: Option<crate::properties::Draft>,
    pub source: Option<String>,
    pub changed: bool,
    pub jump: Option<usize>,
    pub caret: Caret,
    focus: Option<Caret>,
    active: Option<usize>,
    cell_cursor: Option<usize>,
    typing_style: Option<(&'static str, Range<usize>)>,
    pending: Vec<Event>,
    heights: Vec<f32>,
    width: f32,
    images: HashMap<String, Option<TextureHandle>>,
    action: Option<Action>,
    dragging: Option<usize>,
    choice: usize,
    live_menu: bool,
    dismissed: bool,
    serial: u64,
    zoom: Vec<usize>,
    reset_scroll: bool,
}

fn select(ctx: &Context, id: Id, range: Range<usize>) {
    ctx.memory_mut(|m| m.request_focus(id));
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(range.start),
        CCursor::new(range.end),
    )));
    state.store(ctx, id);
}

fn key(ui: &Ui, m: Modifiers, k: Key) -> bool {
    ui.input_mut(|input| {
        if m == Modifiers::NONE && k != Key::Enter && (input.modifiers.shift || input.modifiers.alt)
        {
            return false;
        }
        input.consume_key(m, k)
    })
}

fn read_image(ctx: &Context, path: &Path) -> io::Result<(Vec<u8>, &'static str, TextureHandle)> {
    const LIMIT: u64 = 96 * 1024 * 1024;
    if !path.is_file() {
        return Err(io::Error::other("Choose a local image file."));
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other("Choose an image under 96 MiB."));
    }
    let mut reader = image::ImageReader::new(io::Cursor::new(&bytes)).with_guessed_format()?;
    let ext = match reader.format() {
        Some(image::ImageFormat::Png) => "png",
        Some(image::ImageFormat::Jpeg) => "jpg",
        Some(image::ImageFormat::WebP) => "webp",
        _ => return Err(io::Error::other("Choose a PNG, JPEG or WebP image.")),
    };
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(LIMIT);
    reader.limits(limits);
    let mut image = reader.decode().map_err(io::Error::other)?;
    if image.width() > 2000 || image.height() > 2000 {
        image = image.thumbnail(2000, 2000)
    }
    let rgba = image.into_rgba8();
    let data = ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    Ok((
        bytes,
        ext,
        ctx.load_texture(path.to_string_lossy(), data, TextureOptions::LINEAR),
    ))
}

impl Editor {
    pub fn new(body: &str) -> Self {
        Self {
            doc: Document::new(body),
            property_draft: None,
            source: None,
            changed: false,
            jump: None,
            caret: Caret(0, 0),
            focus: body.is_empty().then_some(Caret(0, 0)),
            active: None,
            cell_cursor: None,
            typing_style: None,
            pending: vec![],
            heights: vec![],
            width: 0.,
            images: HashMap::new(),
            action: None,
            dragging: None,
            choice: 0,
            live_menu: false,
            dismissed: false,
            serial: 0,
            zoom: vec![],
            reset_scroll: false,
        }
    }
    pub fn markdown(&self) -> String {
        self.source.clone().unwrap_or_else(|| self.doc.markdown())
    }
    pub fn visible_blocks(&self) -> Range<usize> {
        self.zoom
            .last()
            .map_or(0..self.doc.blocks.len(), |&i| self.doc.subtree(i))
    }

    pub fn park(&mut self) {
        self.images.clear();
        self.dragging = None;
        self.doc.end_typing();
        if self.active.take().is_some() {
            self.focus = Some(self.caret);
        }
    }

    pub fn jump_to(&mut self, i: usize) {
        self.jump = Some(i);
        self.focus = None;
        self.active = None;
        self.caret = Caret(i, 0);
    }

    fn next_visible(&self, i: usize) -> usize {
        if self.doc.blocks[i].folded {
            self.doc.fold_end(i).min(self.visible_blocks().end)
        } else {
            i + 1
        }
    }

    fn previous_visible(&self, i: usize) -> usize {
        (self.visible_blocks().start..i - 1)
            .find(|&j| self.doc.blocks[j].folded && self.doc.fold_end(j) >= i)
            .unwrap_or(i - 1)
    }

    pub fn toggle_fold(&mut self, i: usize) {
        if !self.visible_blocks().contains(&i) {
            return;
        }
        self.set_fold(i, !self.doc.blocks[i].folded);
    }

    fn set_fold(&mut self, i: usize, folded: bool) {
        let end = self.doc.fold_end(i);
        if folded && end <= i + 1 {
            return;
        }
        self.doc.blocks[i].folded = folded;
        if folded && (i + 1..end).contains(&self.caret.0) {
            self.active = None;
            self.focus = None;
            self.caret = Caret(i, 0);
        }
        self.dragging = None;
        self.doc.end_typing();
    }

    pub fn fold_all(&mut self, fold: bool) {
        for i in self.visible_blocks() {
            if self.doc.blocks[i].folded != fold {
                self.set_fold(i, fold);
            }
        }
    }

    fn move_block(&mut self, from: usize, destination: usize, pos: usize) {
        let end = self.next_visible(from);
        if (from..=end).contains(&destination) {
            return;
        }
        let to = if destination > from {
            destination - (end - from)
        } else {
            destination
        };
        self.doc.move_range(from..end, to);
        self.modified(Caret(to, pos));
    }

    fn move_by_key(&mut self, i: usize, up: bool, pos: usize) {
        let range = self.visible_blocks();
        if self.zoom.last() == Some(&i) {
            return;
        }
        if up && i > range.start {
            let prev = self.previous_visible(i);
            if self.zoom.last() != Some(&prev) {
                self.move_block(i, prev, pos);
            }
        } else if !up {
            let next = self.next_visible(i);
            if next < range.end {
                self.move_block(i, self.next_visible(next), pos);
            }
        }
    }

    fn set_depth(&mut self, depth: usize) {
        self.zoom.truncate(depth);
        self.active = None;
        self.focus = None;
        self.dragging = None;
        self.jump = None;
        self.heights.clear();
        self.reset_scroll = true;
        self.caret = Caret(self.zoom.last().copied().unwrap_or(0), 0);
    }

    pub fn zoom_in(&mut self, i: usize) {
        if self.zoom.last() != Some(&i) && self.visible_blocks().contains(&i) {
            self.doc.blocks[i].folded = false;
            self.zoom.push(i);
            self.set_depth(self.zoom.len());
        }
    }

    pub fn zoom_at_caret(&mut self) {
        let pos = self.caret;
        self.zoom_in(pos.0);
        if self.zoom.last() == Some(&pos.0) {
            self.focus(pos);
        }
    }

    pub fn zoom_out(&mut self) {
        if let Some(&i) = self.zoom.last() {
            self.set_depth(self.zoom.len() - 1);
            self.jump = Some(i);
            self.caret = Caret(i, 0);
        }
    }

    fn child_indent(&self) -> String {
        let Some(&i) = self.zoom.last() else {
            return String::new();
        };
        let b = &self.doc.blocks[i];
        if matches!(b.kind(), Kind::Heading(_)) {
            b.indent().into()
        } else {
            format!("{}  ", b.indent())
        }
    }

    fn insert_blank(&mut self, at: usize) {
        let block = Block {
            prefix: self.child_indent(),
            ..Default::default()
        };
        self.doc.change(at..at, vec![block], self.caret);
        self.modified(Caret(at, 0));
    }

    fn display_kind(&self, i: usize) -> Kind {
        match self.doc.blocks[i].kind() {
            kind @ (Kind::Code | Kind::Live | Kind::Image | Kind::Divider | Kind::Table) => kind,
            _ if self.zoom.last() == Some(&i) => Kind::Heading(1),
            kind => kind,
        }
    }

    pub fn toggle_source(&mut self) {
        self.zoom.clear();
        if let Some(src) = self.source.take() {
            if self.doc.markdown() != src {
                let folds = self.doc.folds();
                self.doc = Document::new(&src);
                self.doc.restore_folds(&folds);
                self.heights.clear();
            }
        } else {
            self.source = Some(self.doc.markdown());
        }
        self.active = None;
        self.focus = None;
        self.caret = Caret(0, 0);
        self.serial += 1;
    }
    fn focus(&mut self, pos: Caret) {
        self.typing_style = None;
        let i = pos.0.min(self.doc.blocks.len() - 1);
        let block = &self.doc.blocks[i];
        let last = block.table.as_ref().map_or_else(
            || Inline::layout(block.kind(), block.label(), f32::INFINITY).len(),
            |t| t.rows.len() * t.columns() - 1,
        );
        self.caret = Caret(i, pos.1.min(last));
        self.cell_cursor = None;
        self.focus = Some(self.caret);
        self.active = None;
        self.dismissed = false;
        self.live_menu = false;
        self.choice = 0;
    }
    fn modified(&mut self, pos: Caret) {
        self.changed = true;
        self.focus(pos);
    }
    pub fn undo(&mut self, redo: bool) {
        if let Some(pos) = self.doc.undo(redo, self.caret) {
            self.modified(pos)
        }
    }
    fn convert(&mut self, i: usize, marker: &str, slash: bool) {
        if marker == "table" {
            let b = &self.doc.blocks[i];
            let replace = slash || b.text.is_empty();
            let at = if replace { i } else { i + 1 };
            let indent = if !replace && self.zoom.last() == Some(&i) {
                self.child_indent()
            } else {
                b.indent().to_owned()
            };
            let block = Block::from_table(indent, Table::blank());
            self.doc.change(at..i + 1, vec![block], self.caret);
            self.modified(Caret(at, 0));
            return;
        }
        if marker == "![" {
            let b = &self.doc.blocks[i];
            let replace = slash || b.text.is_empty() || b.kind() == Kind::Image;
            self.action = Some(Action::PickImage(if replace {
                i..i + 1
            } else {
                i + 1..i + 1
            }));
            self.dismissed = true;
            return;
        }
        let mut b = self.doc.blocks[i].clone();
        if slash {
            b.text.clear();
        }
        if marker == "---" && !b.text.is_empty() {
            self.doc
                .change(i + 1..i + 1, vec![Block::parse("---")], self.caret);
            self.changed = true;
            return;
        }
        b.convert(marker);
        let cursor = if marker == "```" {
            0
        } else {
            b.text.chars().count()
        };
        let mut items = vec![b];
        if marker == "---" {
            items.push(Block::default());
        }
        self.doc.change(i..i + 1, items, self.caret);
        self.modified(if marker == "---" {
            Caret(i + 1, 0)
        } else {
            Caret(i, cursor)
        });
    }

    pub fn insert_generated(&mut self, i: usize, output: &str) {
        let block = &self.doc.blocks[i];
        let replace = block.text.is_empty();
        let start = if replace {
            i
        } else if matches!(block.kind(), Kind::Heading(_)) {
            i + 1
        } else {
            self.doc.subtree(i).end
        };
        let root = self.zoom.last() == Some(&i);
        let indent = if root && !replace {
            self.child_indent()
        } else {
            block.indent().to_owned()
        };
        let mut blocks = parse(output.trim());
        for b in &mut blocks {
            b.prefix.insert_str(0, &indent);
            if let Some(table) = &b.table {
                b.text = table.markdown(&b.prefix);
            }
        }
        if replace && !block.prefix.trim().is_empty() && blocks[0].kind() == Kind::Text {
            blocks[0].prefix = block.prefix.clone();
        }
        let end = start + blocks.len() - 1;
        let caret = Caret(end, blocks.last().unwrap().text.chars().count());
        self.doc
            .change(start..start + usize::from(replace), blocks, self.caret);
        while !self.visible_blocks().contains(&end) && !self.zoom.is_empty() {
            self.zoom_out();
        }
        self.jump = Some(start);
        self.modified(caret);
    }

    pub fn insert_image(
        &mut self,
        ctx: &Context,
        root: &Path,
        note: &str,
        range: Range<usize>,
        file: &Path,
    ) -> io::Result<()> {
        let (bytes, ext, texture) = read_image(ctx, file)?;
        let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("Image");
        let markdown = vault::store_image(root, note, stem, ext, &bytes)?;
        let mut block = Block::parse(&markdown);
        let i = range.start;
        if range.is_empty() {
            block.prefix = self.child_indent();
        } else {
            block.prefix = self.doc.blocks[i].indent().to_owned();
        }
        self.images
            .insert(block.image().unwrap().into(), Some(texture));
        self.doc.change(range, vec![block], self.caret);
        self.active = None;
        self.focus = None;
        self.caret = Caret(i, 0);
        self.changed = true;
        self.jump = Some(i);
        ctx.request_repaint();
        Ok(())
    }

    fn suggestions(&self, idx: &Index, i: usize) -> Option<(usize, Vec<Suggestion>)> {
        if self.dismissed {
            return None;
        }
        let b = &self.doc.blocks[i];
        if b.kind() == Kind::Code {
            return None;
        }
        let at = Inline::layout(b.kind(), b.label(), f32::INFINITY)
            .hit(self.caret.1)
            .0;
        let before = &b.text[..byte(&b.text, at)];
        if let Some(query) = before.strip_prefix('/')
            && before == b.text
        {
            let q = query.to_lowercase();
            let matches = |p: Provider| q.len() >= 2 && p.scheme().starts_with(&q) && q != "im";
            if self.live_menu || LIVE_PROVIDERS.iter().any(|(_, p, _)| matches(*p)) {
                return Some((
                    0,
                    LIVE_PROVIDERS
                        .iter()
                        .copied()
                        .filter(|(_, p, _)| self.live_menu || matches(*p))
                        .map(|(name, p, icon)| (name.into(), p.scheme().into(), icon.into()))
                        .collect(),
                ));
            }
            let items = TYPES
                .iter()
                .chain([
                    &("Live Blocks   ›", "live", "link"),
                    &("AI Generate…", "ai", "spark"),
                ])
                .filter(|(label, _, _)| label.to_lowercase().contains(&q))
                .map(|(label, prefix, icon)| {
                    (label.to_string(), prefix.to_string(), icon.to_string())
                })
                .collect();
            Some((0, items))
        } else if let Some((head, query)) = before.rsplit_once("[[")
            && !query.contains([']', '|'])
        {
            let q = query.to_lowercase();
            let items = idx
                .notes
                .keys()
                .filter(|p| p.to_lowercase().contains(&q))
                .take(8)
                .map(|p| {
                    (
                        idx.link_name(p).to_owned(),
                        idx.link_name(p).to_owned(),
                        String::new(),
                    )
                })
                .collect();
            Some((head.len() + 2, items))
        } else {
            None
        }
    }

    fn suggest(&mut self, ui: &mut Ui, idx: &Index, i: usize, anchor: Pos2) -> bool {
        let Some((start, items)) = self.suggestions(idx, i) else {
            return false;
        };
        if items.is_empty() {
            return false;
        }
        let n = items.len();
        self.choice = self.choice.min(n - 1);
        if key(ui, Modifiers::NONE, Key::ArrowDown) {
            self.choice = (self.choice + 1) % n
        }
        if key(ui, Modifiers::NONE, Key::ArrowUp) {
            self.choice = (self.choice + n - 1) % n
        }
        if key(ui, Modifiers::NONE, Key::Escape) {
            if self.live_menu {
                self.live_menu = false;
                self.choice = 0;
                ui.ctx().request_repaint();
                return false;
            }
            self.dismissed = true;
            return false;
        }
        let mut accept = key(ui, Modifiers::NONE, Key::Enter) || key(ui, Modifiers::NONE, Key::Tab);
        let screen = ui.ctx().content_rect();
        let height = (32. * n as f32 + 14.).min(screen.height() - 12.);
        let y = if anchor.y + height > screen.bottom() {
            (anchor.y - height - 31.).max(5.)
        } else {
            anchor.y
        };
        Area::new("suggest".into())
            .order(Order::Foreground)
            .fixed_pos(pos2(anchor.x, y))
            .show(ui.ctx(), |ui| {
                popup().show(ui, |ui| {
                    ui.set_width(228.);
                    for (j, (label, _, symbol)) in items.iter().enumerate() {
                        let r = slot(ui, 32.);
                        let res = click(ui, r, label);
                        if res.hovered() && ui.input(|s| s.pointer.is_moving()) {
                            self.choice = j;
                        }
                        if self.choice == j {
                            ui.painter().rect_filled(r, 5., color::active());
                        }
                        if matches!(symbol.as_str(), "image" | "spark" | "table" | "link") {
                            icon(
                                ui.painter(),
                                r.left_center() + vec2(19., 0.),
                                18.,
                                color::mint(),
                                symbol,
                            );
                        } else if start == 0 {
                            ui.painter().text(
                                r.left_center() + vec2(19., 0.),
                                Align2::CENTER_CENTER,
                                symbol,
                                bold(14.),
                                color::mint(),
                            );
                        } else {
                            icon(
                                ui.painter(),
                                r.left_center() + vec2(18., 0.),
                                16.,
                                color::mint(),
                                "file",
                            )
                        }
                        text(
                            ui.painter(),
                            r.left_center() + vec2(39., 0.),
                            label,
                            font(16.),
                            color::body(),
                        );
                        if res.clicked() {
                            self.choice = j;
                            accept = true;
                        }
                    }
                });
            });
        if accept {
            let value = &items[self.choice].1;
            if start == 0 {
                if value == "live" {
                    self.focus(self.caret);
                    self.live_menu = true;
                } else if let Some(&(_, provider, _)) =
                    LIVE_PROVIDERS.iter().find(|(_, p, _)| p.scheme() == value)
                {
                    self.live_menu = false;
                    self.dismissed = true;
                    self.active = None;
                    self.action = Some(Action::PickLive(i, provider));
                } else if value == "ai" {
                    let mut block = self.doc.blocks[i].clone();
                    block.text.clear();
                    self.doc.change(i..i + 1, vec![block], self.caret);
                    self.changed = true;
                    self.caret = Caret(i, 0);
                    self.dismissed = true;
                    self.action = Some(Action::Generate(i));
                } else {
                    self.convert(i, value, true)
                }
            } else {
                let mut b = self.doc.blocks[i].clone();
                let mut end = byte(
                    &b.text,
                    Inline::layout(b.kind(), b.label(), f32::INFINITY)
                        .hit(self.caret.1)
                        .0,
                );
                if b.text[end..].starts_with("]]") {
                    end += 2
                }
                let pos = Inline::layout(b.kind(), &b.text[..start - 2], f32::INFINITY).len()
                    + value.chars().count();
                b.text.replace_range(start..end, &format!("{value}]]"));
                self.doc.change(i..i + 1, vec![b], self.caret);
                self.modified(Caret(i, pos));
            }
        }
        accept
    }

    fn keyboard(&mut self, ui: &Ui, i: usize, sel: Range<usize>, galley: &Galley) -> bool {
        let b = &self.doc.blocks[i];
        let len = galley.text().chars().count();
        let range = self.visible_blocks();
        let n = range.end;
        let root = self.zoom.last() == Some(&i);
        let pos = sel.start;
        let row = galley.layout_from_cursor(CCursor::new(pos)).row;
        let up = key(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowUp);
        let down = key(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowDown);
        if up || down {
            self.move_by_key(i, up, pos);
            return self.focus.is_some();
        } else if b.kind() == Kind::Code && key(ui, Modifiers::COMMAND, Key::Enter) {
            self.insert_blank(i + 1);
        } else if b.kind() != Kind::Code && key(ui, Modifiers::NONE, Key::Enter) {
            let cursor = self.doc.split(i, sel, root.then(|| self.child_indent()));
            self.modified(cursor);
        } else if sel.is_empty() && pos == 0 && key(ui, Modifiers::NONE, Key::Backspace) {
            if !b.prefix.is_empty() {
                let mut b = b.clone();
                b.prefix.clear();
                self.doc.change(i..i + 1, vec![b], self.caret);
                self.modified(Caret(i, 0));
            } else if i > range.start {
                let prev = self.previous_visible(i);
                if prev + 1 < i {
                    self.toggle_fold(prev);
                    self.focus(Caret(i, pos));
                    return true;
                }
                if matches!(
                    self.doc.blocks[prev].kind(),
                    Kind::Live | Kind::Image | Kind::Divider
                ) && !b.text.is_empty()
                {
                    return false;
                }
                let cursor = self.doc.merge(i);
                self.modified(cursor);
            } else {
                return false;
            }
        } else if sel.is_empty() && pos == len && i + 1 < n && key(ui, Modifiers::NONE, Key::Delete)
        {
            if self.next_visible(i) > i + 1 {
                self.toggle_fold(i);
                self.focus(Caret(i, pos));
                return true;
            }
            if matches!(
                self.doc.blocks[i + 1].kind(),
                Kind::Live | Kind::Image | Kind::Divider
            ) && !b.text.is_empty()
            {
                return false;
            }
            let cursor = self.doc.merge(i + 1);
            self.modified(cursor);
        } else if b.kind() != Kind::Code && ui.input(|k| k.key_pressed(Key::Tab)) {
            let mut b = b.clone();
            if key(ui, Modifiers::SHIFT, Key::Tab) {
                let n = b.indent().bytes().take(2).count();
                b.prefix.drain(..n);
            } else if key(ui, Modifiers::NONE, Key::Tab) {
                b.prefix.insert_str(0, "  ");
            }
            self.doc.change(i..i + 1, vec![b], self.caret);
            self.modified(Caret(i, pos));
        } else if sel.is_empty()
            && i > range.start
            && ((row == 0 && key(ui, Modifiers::NONE, Key::ArrowUp))
                || (pos == 0 && key(ui, Modifiers::NONE, Key::ArrowLeft)))
        {
            let mut prev = self.previous_visible(i);
            while matches!(
                self.doc.blocks[prev].kind(),
                Kind::Live | Kind::Image | Kind::Divider
            ) {
                if prev == range.start {
                    return false;
                }
                prev = self.previous_visible(prev);
            }
            self.focus(Caret(prev, usize::MAX));
        } else if sel.is_empty()
            && self.next_visible(i) < n
            && ((row + 1 >= galley.rows.len() && key(ui, Modifiers::NONE, Key::ArrowDown))
                || (pos == len && key(ui, Modifiers::NONE, Key::ArrowRight)))
        {
            let mut next = self.next_visible(i);
            while next < n
                && matches!(
                    self.doc.blocks[next].kind(),
                    Kind::Live | Kind::Image | Kind::Divider
                )
            {
                next = self.next_visible(next);
            }
            if next >= n {
                return false;
            }
            self.focus(Caret(next, 0));
        } else {
            for (k, marker) in [(Key::B, "**"), (Key::I, "*")] {
                if key(ui, Modifiers::COMMAND, k) {
                    if b.kind() == Kind::Code {
                        return false;
                    }
                    if sel.is_empty() {
                        self.typing_style = if self
                            .typing_style
                            .as_ref()
                            .is_some_and(|(m, _)| *m == marker)
                        {
                            None
                        } else {
                            Some((marker, pos..pos))
                        };
                        return false;
                    }
                    let mut b = b.clone();
                    let inline = Inline::layout(b.kind(), b.label(), f32::INFINITY);
                    // The inline parser cannot nest emphasis around links. Preserve their targets.
                    if inline.contains_link(&sel) {
                        return false;
                    }
                    b.text = inline.slice(b.label(), 0..pos)
                        + marker
                        + &galley.text()[byte(galley.text(), pos)..byte(galley.text(), sel.end)]
                        + marker
                        + &inline.slice(b.label(), sel.end..inline.len())
                        + &b.text[b.label().len()..];
                    self.doc.change(i..i + 1, vec![b], self.caret);
                    self.modified(Caret(i, sel.end));
                    return true;
                }
            }
            return false;
        }
        true
    }

    fn stage_input(&mut self, ctx: &Context) {
        // TextEdit and block commands must see batched keystrokes in order.
        ctx.input_mut(|input| {
            if !self.pending.is_empty() {
                self.pending.append(&mut input.events);
                std::mem::swap(&mut self.pending, &mut input.events);
            }
            let mut text = false;
            let mut command = false;
            for (j, event) in input.events.iter().enumerate() {
                match event {
                    Event::Text(_) | Event::Paste(_) | Event::Cut => {
                        if !command {
                            text = true;
                            continue;
                        }
                    }
                    Event::Key {
                        pressed: true,
                        key:
                            Key::Enter
                            | Key::Tab
                            | Key::Backspace
                            | Key::Delete
                            | Key::ArrowUp
                            | Key::ArrowDown
                            | Key::ArrowLeft
                            | Key::ArrowRight,
                        ..
                    } => {
                        if !text && !command {
                            command = true;
                            continue;
                        }
                    }
                    _ => continue,
                }
                self.pending = input.events.split_off(j);
                break;
            }
        });
        if !self.pending.is_empty() {
            ctx.request_repaint();
        }
    }

    fn edit(&mut self, ui: &mut Ui, i: usize, idx: &Index, focused: bool) {
        let id = ui.make_persistent_id(("input", self.serial, i));
        let ctx = ui.ctx().clone();
        if focused {
            select(&ctx, id, self.caret.1..self.caret.1);
        }
        let mut b = self.doc.blocks[i].clone();
        let kind = b.kind();
        let display = self.display_kind(i);
        let (f, _, height) = typography(display);
        let w = ui.available_width();
        let inline = Inline::layout(display, b.label(), w);
        let mut visible = inline.job.text.clone();
        let mut layouter = |ui: &Ui, buf: &dyn TextBuffer, width: f32| {
            let mut job = if buf.as_str() == inline.job.text {
                inline.job.clone()
            } else {
                text::LayoutJob::simple(buf.as_str().into(), f.clone(), color::text(), width)
            };
            job.wrap.max_width = width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let state = TextEditState::load(&ctx, id).unwrap_or_default();
        let sel = state
            .cursor
            .char_range()
            .map_or(self.caret.1..self.caret.1, |r| r.as_sorted_char_range());
        let mut done = false;
        if ctx.memory(|m| m.has_focus(id)) {
            self.stage_input(&ctx);
            if kind == Kind::Text
                && b.text.is_empty()
                && let Some(data) = grid::take_paste(ui, false)
            {
                let table = Block::from_table(b.prefix, Table::from_tsv(&data));
                self.doc.change(i..i + 1, vec![table], self.caret);
                self.modified(Caret(i, 0));
                ctx.request_discard("Paste table");
                return;
            }
            let g = layouter(ui, &visible, w);
            let anchor = ui.cursor().min
                + g.pos_from_cursor(CCursor::new(self.caret.1))
                    .left_bottom()
                    .to_vec2()
                + vec2(0., 3.);
            done = self.suggest(ui, idx, i, anchor) || self.keyboard(ui, i, sel.clone(), &g);
        }
        if done {
            ui.add_space(height);
            ctx.request_discard("Block keyboard action");
            return;
        }
        let mut edit = TextEdit::multiline(&mut visible)
            .id(id)
            .font(f.clone())
            .layouter(&mut layouter)
            .hint_text("Type / for blocks, [[ to link a note…")
            .frame(false)
            .margin(0)
            .desired_rows(1)
            .desired_width(f32::INFINITY)
            .lock_focus(true);
        if kind != Kind::Code {
            edit = edit.return_key(None);
        }
        let out = edit.show(ui);
        if !out.response.has_focus() {
            self.active = None;
        }
        if focused {
            out.response.scroll_to_me(None);
        }
        if let Some(cursor) = out.cursor_range {
            self.caret = Caret(i, cursor.primary.index);
        }
        if !out.response.has_focus()
            || !sel.is_empty()
            || self
                .typing_style
                .as_ref()
                .is_some_and(|(_, r)| r.end != sel.start)
        {
            self.typing_style = None;
        }
        if out.response.changed() {
            b.text = if kind == Kind::Code {
                let fence = b.text.lines().next().unwrap();
                format!("{fence}\n{visible}\n```")
            } else {
                let label = b.label();
                let edited = if let Some((marker, run)) = &mut self.typing_style
                    && self.caret.1 > run.end
                    && !visible.contains('\n')
                {
                    let before = inline.slice(label, 0..run.start);
                    let after = inline.slice(label, run.end..inline.len());
                    run.end = self.caret.1;
                    before
                        + marker
                        + &visible[byte(&visible, run.start)..byte(&visible, run.end)]
                        + marker
                        + &after
                } else {
                    self.typing_style = None;
                    inline.edited(label, &visible, self.caret.1)
                };
                edited + &b.text[label.len()..]
            };
            self.choice = 0;
            self.live_menu = false;
            self.dismissed = false;
            if kind != Kind::Code && b.text.contains('\n') {
                let mut pieces = parse(&b.text.replace("\r\n", "\n"));
                let first = &mut pieces[0];
                if let Some(table) = &first.table {
                    first.prefix.insert_str(0, b.indent());
                    first.text = table.markdown(&first.prefix);
                } else {
                    first.prefix.insert_str(0, &b.prefix);
                }
                let end = pieces.last().unwrap().text.chars().count();
                let len = pieces.len();
                self.doc.change(i..i + 1, pieces, Caret(i, sel.start));
                self.modified(Caret(i + len - 1, end));
            } else {
                b.autocomplete();
                let rendered = Inline::layout(b.kind(), b.label(), w);
                let reflow = rendered.job.text != visible
                    || matches!(b.kind(), Kind::Live | Kind::Image | Kind::Divider);
                self.doc.edit(i, b, sel.start);
                self.changed = true;
                if reflow {
                    let tail = visible.chars().count().saturating_sub(self.caret.1);
                    self.focus(Caret(i, rendered.len().saturating_sub(tail)));
                    ctx.request_discard("Render formatting");
                }
            }
            ctx.request_repaint();
        }
    }
    pub fn insert_live(&mut self, i: usize, markdown: String) {
        let original = &self.doc.blocks[i];
        let mut block = Block::parse(&markdown);
        block.prefix = original.indent().to_owned();
        let mut blocks = vec![block];
        let inserting = original.kind() != Kind::Live;
        if inserting && i + 1 == self.doc.blocks.len() {
            blocks.push(Block::default())
        }
        self.doc.change(i..i + 1, blocks, self.caret);
        self.modified(Caret(i + usize::from(inserting), 0));
    }

    fn delete_block(&mut self, i: usize) {
        if self.zoom.last() == Some(&i) {
            self.zoom_out()
        }
        let v = if self.doc.blocks.len() == 1 {
            vec![Block::default()]
        } else {
            vec![]
        };
        self.doc.change(i..i + 1, v, self.caret);
        self.modified(Caret(i.min(self.doc.blocks.len() - 1), 0));
    }

    fn image_block(&mut self, ui: &mut Ui, i: usize, root: &Path, path: &str) {
        let url = self.doc.blocks[i].image().unwrap();
        let texture = self.images.entry(url.into()).or_insert_with(|| {
            let note = vault::checked(root, path).ok()?;
            let file = vault::checked(note.parent()?, &url.replace("%20", " ")).ok()?;
            read_image(ui.ctx(), &file)
                .ok()
                .map(|(_, _, texture)| texture)
        });
        let r = if let Some(texture) = texture {
            let size = texture.size_vec2();
            let scale = (ui.available_width() / size.x).min(360. / size.y);
            let r = ui.allocate_space(size * scale).1;
            Image::new(&*texture).corner_radius(10).paint_at(ui, r);
            r
        } else {
            let r = slot(ui, 44.);
            ui.painter().rect_filled(r, 7., color::surface());
            icon(
                ui.painter(),
                r.left_center() + vec2(20., 0.),
                19.,
                color::muted(),
                "image",
            );
            text(
                ui.painter(),
                r.left_center() + vec2(40., 0.),
                "Image unavailable · Replace image…",
                font(15.),
                color::body(),
            );
            r
        };
        if texture.is_none() && click(ui, r, "Replace image").clicked() {
            self.action = Some(Action::PickImage(i..i + 1));
        }
    }

    fn preview(&mut self, ui: &mut Ui, i: usize) -> Option<Action> {
        let b = &self.doc.blocks[i];
        let kind = b.kind();
        if kind == Kind::Divider {
            let r = slot(ui, 22.);
            line(
                ui.painter(),
                r.left_center(),
                r.right_center(),
                color::line(),
            );
            return None;
        }
        let mut inline = Inline::layout(self.display_kind(i), b.label(), ui.available_width());
        let galley = ui.fonts_mut(|f| f.layout_job(std::mem::take(&mut inline.job)));
        let r = slot(
            ui,
            galley
                .size()
                .y
                .max(if b.text.is_empty() { 18. } else { 26. }),
        );
        let res = ui.interact(r, ui.id().with("preview"), Sense::click_and_drag());
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, galley.text()));
        if b.text.is_empty() && (res.hovered() || self.doc.blocks.len() == 1) {
            text(
                ui.painter(),
                r.left_center(),
                "Type / for blocks, [[ to link a note…",
                font(17.),
                color::dim(),
            );
        }
        if let Some(mouse) = res.hover_pos().or(res.interact_pointer_pos()) {
            let cursor = galley.cursor_from_pos(mouse - r.min);
            let (_, link) = inline.hit(cursor.index);
            let link = link.filter(|_| mouse.x < r.min.x + galley.size().x + 2.);
            ui.ctx().set_cursor_icon(if link.is_some() {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Text
            });
            if res.clicked() || res.drag_started() {
                if let Some(link) = link {
                    return Some(Action::Link(link.to_owned()));
                }
                self.focus(Caret(i, cursor.index));
            }
        }
        ui.painter().galley(r.min, galley, color::body());
        None
    }

    fn disclosure(&mut self, ui: &mut Ui, i: usize, mid: Pos2, count: usize) {
        let folded = self.doc.blocks[i].folded;
        let button = Rect::from_center_size(mid, vec2(20., 22.));
        let label = if folded { "Expand" } else { "Collapse" };
        let res = ui
            .interact(button, ui.id().with(("fold", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!(
                "{label} {count} {}   ⌘ ⌥ F",
                if count == 1 { "block" } else { "blocks" }
            ));
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        if folded || res.hovered() {
            ui.painter().rect_filled(
                button,
                5.,
                if folded {
                    color::active()
                } else {
                    color::hover()
                },
            );
        }
        icon(
            ui.painter(),
            mid,
            17.,
            if folded || res.hovered() {
                color::mint()
            } else {
                color::muted()
            },
            if folded { "right" } else { "down" },
        );
        if res.clicked() {
            self.toggle_fold(i);
            ui.ctx().request_discard("Fold blocks");
        }
    }

    fn handle(
        &mut self,
        ui: &mut Ui,
        i: usize,
        r: Rect,
        mid: Pos2,
        link_name: &str,
        live: &mut crate::live::Live,
    ) {
        let over = ui.rect_contains_pointer(r.expand2(vec2(0., 2.)));
        let grip = Rect::from_center_size(mid, vec2(19., 25.));
        let res = ui
            .interact(grip, ui.id().with(("handle", i)), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Grab);
        let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&res));
        if over || open || self.dragging == Some(i) || self.active == Some(i) {
            if res.hovered() {
                ui.painter().rect_filled(grip, 4., color::hover());
            }
            icon(ui.painter(), mid, 18., color::muted(), "handle");
        }
        if res.drag_started() && self.zoom.last() != Some(&i) {
            self.dragging = Some(i);
        }
        Popup::from_toggle_button_response(&res)
            .frame(popup())
            .width(202.)
            .show(|ui| {
                ui.set_width(192.);
                let root = self.zoom.last() == Some(&i);
                let (label, shortcut) = if root {
                    ("Zoom out", "⌥ ⌘ ←")
                } else {
                    ("Zoom in", "⌥ ⌘ →")
                };
                if row(ui, "expand", label, shortcut, false).clicked() {
                    if root {
                        self.zoom_out();
                    } else {
                        self.zoom_in(i);
                    }
                    ui.ctx().request_discard("Outline zoom");
                    return;
                }
                rule(ui, 8.);
                if let Some(reference) = LiveBlockRef::parse(&self.doc.blocks[i].text)
                    && self.doc.blocks[i].kind() == Kind::Live
                {
                    let label = match reference.provider {
                        Provider::Imdb => "Change movie…",
                        Provider::Fide => "Change player…",
                        Provider::ChessResults => "Change result…",
                    };
                    if row(ui, "reload", "Reload", "", false).clicked() {
                        live.reload(ui.ctx(), reference);
                    }
                    if row(ui, "image", label, "", false).clicked() {
                        self.action = Some(Action::PickLive(i, reference.provider));
                    }
                } else {
                    if row(ui, "spark", "AI Generate…", "/ai", false).clicked() {
                        self.action = Some(Action::Generate(i));
                    }
                    if let Some(table) = &self.doc.blocks[i].table {
                        if row(ui, "copy", "Copy table", "", false)
                            .on_hover_text("Copy cells for a spreadsheet")
                            .clicked()
                        {
                            ui.ctx().copy_text(table.tsv());
                        }
                    } else {
                        for &(label, marker, symbol) in TYPES {
                            let image = symbol == "image";
                            let label = if image && self.doc.blocks[i].kind() == Kind::Image {
                                "Replace image…"
                            } else {
                                label
                            };
                            if row(ui, symbol, label, "", false).clicked() {
                                self.convert(i, marker, false);
                            }
                        }
                    }
                }
                rule(ui, 8.);
                let b = &self.doc.blocks[i];
                if !b.text.is_empty()
                    && !matches!(
                        b.kind(),
                        Kind::Live | Kind::Image | Kind::Code | Kind::Divider | Kind::Table
                    )
                    && row(ui, "link", "Copy block link", "", false).clicked()
                {
                    let id = self.doc.reference_block(i);
                    ui.ctx().copy_text(format!("[[{link_name}#^{id}]]"));
                    self.changed = true;
                }
                if row(ui, "copy", "Duplicate block", "", false).clicked() {
                    let mut copy = self.doc.blocks[i].clone();
                    copy.folded = false;
                    copy.text.truncate(copy.label().len());
                    self.doc.change(i + 1..i + 1, vec![copy], self.caret);
                    self.modified(Caret(i + 1, 0));
                }
                if row(ui, "trash", "Delete block", "", false).clicked() {
                    self.delete_block(i);
                }
            });
    }

    fn title(&mut self, ui: &mut Ui, path: &str) -> bool {
        let galley = ui.painter().layout(
            vault::title(path).into(),
            bold(37.),
            color::text(),
            (ui.available_width() - 36.).max(40.),
        );
        let r = slot(ui, galley.size().y.max(43.));
        let galley_width = galley.size().x;
        ui.painter().galley(r.min, galley, color::text());
        let crlf = self.doc.crlf;
        let props = &mut self.doc.properties;
        let right = r.right() - 14.;
        let show = !props.locked && self.property_draft.is_none() && ui.rect_contains_pointer(r);
        let room = r.width() - galley_width;
        let wide = room > 112.;
        let action = Rect::from_center_size(
            pos2(right - if wide { 34. } else { 0. }, r.center().y),
            vec2(if wide { 96. } else { 28. }, 28.),
        );
        let res = click(
            ui,
            if show { r.with_max_x(action.left()) } else { r },
            "Rename note",
        )
        .on_hover_text("Rename note");
        if show {
            let add = click(ui, action, "Add property");
            let color = if add.hovered() {
                color::mint()
            } else {
                color::muted()
            };
            if add.hovered() {
                ui.painter().rect_filled(action, 6., color::hover());
            }
            icon(
                ui.painter(),
                action.left_center() + vec2(14., 0.),
                15.,
                color,
                "plus",
            );
            if wide {
                text(
                    ui.painter(),
                    action.left_center() + vec2(26., 0.),
                    "Property",
                    font(14.),
                    color,
                );
            }
            if add.clicked() {
                self.property_draft = Some(Default::default());
                self.active = None;
            }
        }
        ui.add_space(13.);
        self.changed |= crate::properties::show(props, ui, crlf, &mut self.property_draft);
        res.clicked()
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        root: &Path,
        path: &str,
        idx: &Index,
        live: &mut crate::live::Live,
    ) -> Option<Action> {
        let width = ui.available_width();
        let pad = ((width - 748.) / 2.).max(46.);
        let body_width = width - pad * 2.;
        if self.width != width {
            self.heights.clear();
            self.width = width;
        }
        let target = self.jump.or(self.focus.map(|p| p.0)).or(self.active);
        while let Some(&i) = self.zoom.last() {
            if i < self.doc.blocks.len() && target.is_none_or(|t| self.doc.subtree(i).contains(&t))
            {
                break;
            }
            self.zoom.pop();
            self.heights.clear();
        }
        let range = self.visible_blocks();
        let base = self
            .zoom
            .last()
            .map_or(0, |&i| self.doc.blocks[i].indent().len());
        let mut scroll = ScrollArea::vertical()
            .id_salt(("editor", root, path, self.source.is_some()))
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(ui, |ui| {
            ui.set_width(width);
            let x = ui.min_rect().left() + pad;
            let make = |ui: &Ui, left: f32| {
                Rect::from_min_size(
                    pos2(x + left, ui.cursor().min.y),
                    vec2(body_width - left, 0.),
                )
            };
            ui.add_space(32.);
            if let Some(source) = &mut self.source {
                let rect = make(ui, 0.);
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    let res = ui.add(
                        TextEdit::multiline(source)
                            .id_salt((root, path, self.serial))
                            .font(FontId::monospace(16.))
                            .frame(false)
                            .desired_rows(25)
                            .desired_width(body_width)
                            .lock_focus(true),
                    );
                    if res.changed() {
                        self.changed = true;
                    }
                });
                return;
            }
            if !self.zoom.is_empty() {
                let rect = make(ui, 0.);
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .link(vault::title(path))
                            .on_hover_text("Show full note")
                            .clicked()
                        {
                            self.set_depth(0);
                        }
                        for depth in 1..self.zoom.len() {
                            let b = &self.doc.blocks[self.zoom[depth - 1]];
                            let rendered = Inline::layout(b.kind(), b.label(), f32::INFINITY);
                            let label = rendered.job.text.lines().next().unwrap_or("").trim();
                            let short = if label.chars().count() > 32 {
                                format!("{}…", label.chars().take(31).collect::<String>())
                            } else {
                                label.to_owned()
                            };
                            ui.label("›");
                            if ui
                                .link(if label.is_empty() { "Untitled" } else { &short })
                                .clicked()
                            {
                                self.set_depth(depth);
                                break;
                            }
                        }
                        ui.label("›");
                        if ui.small_button("Zoom out").on_hover_text("⌥ ⌘ ←").clicked() {
                            self.zoom_out();
                        }
                    });
                });
                if self.reset_scroll {
                    ui.ctx().request_discard("Outline navigation");
                    return;
                }
                ui.add_space(12.);
            }
            let cover = self.doc.blocks[0].kind() == Kind::Image;
            let n = self.doc.blocks.len();
            self.heights.resize(n, 33.);
            let mut drop_at = None;
            let focus = if ui.memory(|m| m.top_modal_layer().is_none()) {
                self.focus.take()
            } else {
                None
            };
            if let Some(Caret(i, _)) = focus {
                self.active = (!matches!(
                    self.doc.blocks[i].kind(),
                    Kind::Live | Kind::Image | Kind::Divider
                ))
                .then_some(i);
            }
            let jump = self.jump.take();
            let mut skip_until = range.start;
            for i in range.start..=range.end {
                if self.zoom.is_empty() && i == usize::from(cover) {
                    if cover {
                        ui.add_space(14.);
                    }
                    let rect = make(ui, 0.);
                    if ui
                        .scope_builder(UiBuilder::new().max_rect(rect), |ui| self.title(ui, path))
                        .inner
                    {
                        self.action = Some(Action::Rename);
                    }
                }
                if i == range.end {
                    break;
                }
                if i < skip_until {
                    continue;
                }
                if self.doc.blocks[i].folded {
                    let end = self.doc.fold_end(i).min(range.end);
                    if end <= i + 1 || target.is_some_and(|t| (i + 1..end).contains(&t)) {
                        // Reveal search hits, outline jumps, anchors and undo targets.
                        self.doc.blocks[i].folded = false;
                    } else {
                        skip_until = end;
                    }
                }
                let top = ui.cursor().min.y;
                let visible = top < ui.clip_rect().max.y + 75.
                    && top + self.heights[i] > ui.clip_rect().min.y - 75.;
                if !visible && self.active != Some(i) && jump != Some(i) {
                    ui.add_space(self.heights[i]);
                    continue;
                }
                let b = &self.doc.blocks[i];
                let kind = b.kind();
                let indent =
                    (b.indent().len().saturating_sub(base) as f32 * 11.).min(body_width * 0.42);
                let inset = match kind {
                    Kind::Bullet | Kind::Task(_) => 27.,
                    Kind::Number => 32.,
                    Kind::Quote => 19.,
                    Kind::Code => 13.,
                    _ => 0.,
                };
                if matches!(kind, Kind::Heading(_)) {
                    ui.add_space(14.)
                }
                if matches!(kind, Kind::Code | Kind::Quote | Kind::Table) {
                    ui.add_space(9.)
                }
                let rect = make(ui, indent + inset);
                let p = pos2(x + indent, rect.top() + 13.);
                let bg = ui.painter().add(Shape::Noop);
                let mut toggle = false;
                match kind {
                    Kind::Task(checked) => {
                        let box_rect = Rect::from_center_size(p + vec2(8.5, 0.), vec2(16.5, 16.5));
                        let response = click(ui, box_rect.expand(3.), "Toggle task");
                        toggle = response.clicked();
                        let color = if checked || response.hovered() {
                            color::mint()
                        } else {
                            color::dim()
                        };
                        ui.painter().rect(
                            box_rect,
                            4.,
                            if checked {
                                color::mint()
                            } else {
                                Color32::TRANSPARENT
                            },
                            Stroke::new(1.450_f32, color),
                            StrokeKind::Inside,
                        );
                        if checked {
                            icon(ui.painter(), box_rect.center(), 15., color::side(), "check");
                        }
                    }
                    Kind::Bullet => {
                        ui.painter()
                            .circle_filled(p + vec2(8., 0.), 3., color::mint());
                    }
                    Kind::Number => {
                        text(ui.painter(), p, b.prefix.trim(), font(17.), color::mint());
                    }
                    _ => {}
                }
                let editing = self.active == Some(i);
                let response = ui
                    .scope_builder(
                        UiBuilder::new()
                            .id_salt(("block", root, path, i))
                            .max_rect(rect),
                        |ui| {
                            if kind == Kind::Table {
                                self.grid(ui, i, editing && focus.is_some());
                                return;
                            }
                            if kind == Kind::Live {
                                use crate::live::Command;
                                match live.card(ui, &self.doc.blocks[i].text) {
                                    Some(Command::Change(provider)) => {
                                        self.action = Some(Action::PickLive(i, provider))
                                    }
                                    Some(Command::Settings) => {
                                        self.action = Some(Action::MovieSettings)
                                    }
                                    Some(Command::Delete) => self.delete_block(i),
                                    None => (),
                                }
                                return;
                            }
                            if kind == Kind::Image {
                                self.image_block(ui, i, root, path);
                                return;
                            }
                            if editing && kind != Kind::Divider {
                                self.edit(ui, i, idx, focus.is_some())
                            } else if let Some(a) = self.preview(ui, i) {
                                self.action = Some(a);
                            }
                        },
                    )
                    .response;
                let r = Rect::from_min_max(
                    pos2(x - 43., rect.top()),
                    pos2(x + body_width, response.rect.bottom()),
                );
                if self.doc.blocks.len() == n
                    && kind == Kind::Text
                    && self.doc.blocks[i].text.is_empty()
                    && rect.width() > 385.
                    && (editing || ui.rect_contains_pointer(r))
                {
                    let button =
                        Rect::from_min_size(rect.right_top() - vec2(76., 0.), vec2(76., 26.));
                    let add =
                        click(ui, button, "Insert table").on_hover_text("Insert table  /table");
                    let color = if add.hovered() {
                        color::mint()
                    } else {
                        color::muted()
                    };
                    if add.hovered() {
                        ui.painter().rect_filled(button, 5., color::active());
                    }
                    icon(
                        ui.painter(),
                        button.left_center() + vec2(15., 0.),
                        16.,
                        color,
                        "table",
                    );
                    text(
                        ui.painter(),
                        button.left_center() + vec2(29., 0.),
                        "Table",
                        font(14.),
                        color,
                    );
                    if add.clicked() {
                        self.convert(i, "table", false);
                    }
                }
                if kind == Kind::Code || kind == Kind::Quote {
                    let panel = r.with_min_x(x + indent).expand2(vec2(0., 8.));
                    ui.painter().set(
                        bg,
                        Shape::rect_filled(
                            panel,
                            6.,
                            if kind == Kind::Code {
                                color::side()
                            } else {
                                color::shade(0x1c2a2a, 0xeff8f4)
                            },
                        ),
                    );
                    if kind == Kind::Quote {
                        ui.painter().rect_filled(
                            panel.with_max_x(panel.left() + 3.),
                            2.,
                            color::mint(),
                        );
                    }
                    ui.add_space(11.);
                }
                if toggle {
                    let mut b = self.doc.blocks[i].clone();
                    b.toggle();
                    self.doc.change(i..i + 1, vec![b], Caret(i, 0));
                    self.changed = true;
                }
                if jump == Some(i) {
                    ui.scroll_to_rect(r, Some(Align::TOP));
                }
                if self.doc.blocks.len() == n {
                    let end = self.doc.fold_end(i).min(range.end);
                    let mut mid = p - vec2(14., 0.);
                    if matches!(kind, Kind::Heading(_)) || self.zoom.last() == Some(&i) {
                        mid.y += (typography(self.display_kind(i)).2 - 26.) / 2.;
                    }
                    if end > i + 1 {
                        self.disclosure(ui, i, mid, end - i - 1);
                        mid.x -= 21.;
                    }
                    self.handle(ui, i, r, mid, idx.link_name(path), live);
                }
                if self.doc.blocks.len() != n || self.reset_scroll {
                    ui.ctx().request_discard("Block count changed");
                    return;
                }
                if let Some(from) = self.dragging
                    && let Some(pos) = ui.input(|s| s.pointer.interact_pos())
                {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if r.expand2(vec2(0., 9.)).contains(pos) && from != i {
                        let after = self.zoom.last() == Some(&i) || pos.y > r.center().y;
                        let y = if after { r.bottom() + 3. } else { r.top() - 3. };
                        ui.painter()
                            .line_segment([pos2(x, y), pos2(r.right(), y)], (2., color::mint()));
                        drop_at = Some(if after { self.next_visible(i) } else { i });
                    }
                }
                ui.add_space(if matches!(kind, Kind::Heading(_)) {
                    8.
                } else {
                    6.
                });
                self.heights[i] = ui.cursor().min.y - top;
            }
            if ui.input(|k| k.pointer.any_released())
                && let Some(from) = self.dragging.take()
                && let Some(to) = drop_at
                && from < n
            {
                self.move_block(from, to, 0);
            }
            let space = slot(ui, ui.available_height().max(85.));
            if ui
                .interact(space, ui.id().with("bottom"), Sense::click())
                .on_hover_cursor(CursorIcon::Text)
                .clicked()
            {
                let last = range.end - 1;
                if self.zoom.last() != Some(&last) && self.doc.blocks[last].text.is_empty() {
                    self.focus(Caret(last, 0));
                } else {
                    self.insert_blank(last + 1);
                }
            }
        });
        if self.focus.is_some() {
            ui.ctx().request_repaint();
        }
        self.action.take()
    }
}
