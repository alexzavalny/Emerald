use super::*;
use std::io;

#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
struct View {
    columns: Vec<String>,
    folder: String,
    filter: String,
    contains: String,
    sort: String,
    descending: bool,
}

fn value<'a>(path: &'a str, e: &'a vault::Entry, key: &str) -> &'a str {
    if key.is_empty() {
        title(path)
    } else {
        e.properties.fields.get(key).map_or("", String::as_str)
    }
}

impl View {
    fn rows<'a>(&self, index: &'a Index) -> Vec<&'a String> {
        let q = self.contains.to_lowercase();
        let prefix = format!("{}/", self.folder);
        let mut rows: Vec<_> = index
            .notes
            .iter()
            .filter(|(p, e)| {
                (self.folder.is_empty() || p.starts_with(&prefix))
                    && (q.is_empty() || value(p, e, &self.filter).to_lowercase().contains(&q))
            })
            .map(|(p, _)| p)
            .collect();
        let get = |p: &'a String| value(p, &index.notes[p], &self.sort);
        let numeric = !self.sort.is_empty()
            && rows
                .iter()
                .map(|p| get(p))
                .filter(|s| !s.is_empty())
                .all(|s| s.parse::<f64>().is_ok());
        rows.sort_by(|a, b| {
            let (a, b) = (get(a), get(b));
            if a.is_empty() || b.is_empty() {
                return a.is_empty().cmp(&b.is_empty());
            }
            let order = if numeric {
                a.parse::<f64>()
                    .unwrap()
                    .total_cmp(&b.parse::<f64>().unwrap())
            } else {
                a.to_lowercase().cmp(&b.to_lowercase())
            };
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        rows
    }
    fn toggle(&mut self, key: &str) {
        self.descending = self.sort == key && !self.descending;
        self.sort = key.into();
    }
}

pub struct Query {
    pub path: String,
    original: String,
    view: View,
    draft: Option<Cell>,
    new_name: String,
}
struct Cell {
    path: String,
    key: String,
    original: String,
    input: String,
    first: bool,
}
pub(super) fn query_path(name: &str) -> io::Result<String> {
    let name = name.trim().strip_suffix(".query").unwrap_or(name.trim());
    let note = vault::note_path(name)?;
    Ok(format!("{}.query", note.strip_suffix(".md").unwrap()))
}

impl App {
    pub(super) fn create_query(&mut self) -> io::Result<()> {
        let path = query_path(&self.query)?;
        let keys: BTreeSet<_> = self
            .idx
            .notes
            .values()
            .flat_map(|e| e.properties.fields.keys().cloned())
            .collect();
        let view = View {
            columns: keys.into_iter().take(5).collect(),
            ..Default::default()
        };
        let raw = serde_json::to_string_pretty(&view)?;
        vault::create(&self.prefs.root, &path, raw.as_bytes())?;
        self.idx.queries.insert(path.clone());
        self.open_query(&path);
        Ok(())
    }
    pub(super) fn open_query(&mut self, path: &str) {
        if !self.save() {
            return;
        }
        let read = || -> io::Result<Query> {
            let original = fs::read_to_string(vault::checked(&self.prefs.root, path)?)?;
            let view: View = serde_json::from_str(&original)?;
            if view.columns.iter().any(|k| !properties::valid_key(k)) {
                return Err(io::Error::other("Invalid column name"));
            }
            Ok(Query {
                path: path.into(),
                original,
                view,
                draft: None,
                new_name: String::new(),
            })
        };
        match read() {
            Ok(b) => {
                self.graph = false;
                self.active_query = Some(b);
            }
            Err(e) => self.error = format!("Cannot open {path}. {e}"),
        }
    }
    fn write_cell(&mut self, cell: Cell) -> io::Result<()> {
        let (mut props, body) = properties::Properties::split(&cell.original);
        if props.locked || !properties::valid_key(&cell.key) {
            return Err(io::Error::other("Edit these properties in source view."));
        }
        if props.fields.get(&cell.key).map_or("", String::as_str) == cell.input {
            return Ok(());
        }
        let crlf = cell.original.contains("\r\n");
        props.set(&cell.key, Some(&cell.input), crlf);
        let updated = props.join(body, crlf);
        let file = vault::checked(&self.prefs.root, &cell.path)?;
        vault::replace(&file, updated.as_bytes(), Some(&cell.original))?;
        self.scan = None;
        self.idx.insert(&cell.path, updated.clone());
        if self.prefs.current == cell.path {
            self.editor.doc.properties = props;
            if self.editor.source.is_some() {
                self.editor.source = Some(updated.clone());
            }
            self.original = updated;
        } else {
            self.parked.remove(&cell.path);
        }
        self.connections();
        Ok(())
    }
    pub(super) fn show_query(&mut self, ui: &mut Ui) {
        let Some(mut b) = self.active_query.take() else {
            return;
        };
        let before = b.view.clone();
        let mut open = None;
        let mut commit = false;
        let mut next = None;
        let mut visible = false;
        ui.push_id(&b.path, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title(&b.path)).font(bold(30.)).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button(RichText::new("+ New note").color(MINT), |ui| {
                        let field =
                            ui.add(TextEdit::singleline(&mut b.new_name).hint_text("Note name"));
                        if ui.button("Create").clicked()
                            || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            let mut create = || -> io::Result<String> {
                                let mut path = vault::note_path(&b.new_name)?;
                                if !b.view.folder.is_empty() {
                                    path = format!("{}/{path}", b.view.folder)
                                }
                                let content = String::new();
                                vault::create(&self.prefs.root, &path, content.as_bytes())?;
                                self.idx.insert(&path, content);
                                self.scan = None;
                                self.rebuild();
                                Ok(path)
                            };
                            match create() {
                                Ok(path) => {
                                    b.new_name.clear();
                                    if !b.view.contains.is_empty() {
                                        open = Some(path);
                                    }
                                    ui.close();

                                    self.error.clear();
                                }
                                Err(e) => self.error = e.to_string(),
                            }
                        }
                    });
                });
            });
            ui.add_space(14.);
            let v = &mut b.view;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(9., 6.);
                ComboBox::from_id_salt("folder")
                    .selected_text(if v.folder.is_empty() {
                        "All folders"
                    } else {
                        &v.folder
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut v.folder, String::new(), "All folders");
                        for f in &self.idx.folders {
                            ui.selectable_value(&mut v.folder, f.clone(), f);
                        }
                    });
                ui.colored_label(MUTED, "Filter");
                ComboBox::from_id_salt("filter")
                    .selected_text(if v.filter.is_empty() {
                        "Name"
                    } else {
                        &v.filter
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut v.filter, String::new(), "Name");
                        for k in &v.columns {
                            ui.selectable_value(&mut v.filter, k.clone(), k);
                        }
                    });
                ui.add(
                    TextEdit::singleline(&mut v.contains)
                        .hint_text("Contains…")
                        .desired_width(140.),
                );
                if !v.contains.is_empty() && ui.small_button("×").clicked() {
                    v.contains.clear()
                }
                let columns = ui.button("Columns");
                Popup::from_toggle_button_response(&columns)
                    .frame(popup().inner_margin(12))
                    .width(300.)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_width(276.);
                        ui.spacing_mut().item_spacing.y = 6.;
                        let keys: BTreeSet<_> = self
                            .idx
                            .notes
                            .values()
                            .flat_map(|e| e.properties.fields.keys())
                            .chain(v.columns.iter())
                            .cloned()
                            .collect();
                        let has_keys = !keys.is_empty();
                        for k in keys {
                            let mut on = v.columns.contains(&k);
                            if ui.checkbox(&mut on, &k).changed() {
                                if on {
                                    v.columns.push(k)
                                } else {
                                    v.columns.retain(|c| c != &k);
                                    if v.filter == k {
                                        v.filter.clear();
                                        v.contains.clear();
                                    }
                                    if v.sort == k {
                                        v.sort.clear();
                                        v.descending = false;
                                    }
                                }
                            }
                        }
                        if has_keys {
                            ui.separator();
                        }
                        if let Some(k) =
                            properties::add_field(ui, |k| v.columns.iter().any(|c| c == k))
                        {
                            v.columns.push(k)
                        }
                    });
            });
            ui.add_space(16.);
            let rows = v.rows(&self.idx);
            ui.colored_label(MUTED, format!("{} notes", rows.len()));
            ui.add_space(8.);
            let width = 260. + v.columns.len() as f32 * 175.;
            ScrollArea::horizontal()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_width(width);
                    let mut sort = None;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        for key in std::iter::once("").chain(v.columns.iter().map(String::as_str)) {
                            let label = if key.is_empty() { "Name" } else { key };
                            let arrow = if key != v.sort {
                                ""
                            } else if v.descending {
                                "  ↓"
                            } else {
                                "  ↑"
                            };
                            let caption = RichText::new(format!("  {label}{arrow}"))
                                .color(if v.sort == key { MINT } else { BODY })
                                .font(bold(15.));
                            if ui
                                .add_sized(
                                    [if key.is_empty() { 260. } else { 175. }, 34.],
                                    Button::new(caption)
                                        .truncate()
                                        .fill(SURFACE)
                                        .corner_radius(0.),
                                )
                                .clicked()
                            {
                                sort = Some(key.to_owned())
                            }
                        }
                    });
                    if let Some(k) = sort {
                        v.toggle(&k)
                    }
                    if rows.is_empty() {
                        ui.add_space(24.);
                        ui.colored_label(
                            MUTED,
                            "No matching notes. Adjust the filter or create a note.",
                        );
                    }
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show_rows(ui, 38., rows.len(), |ui, range| {
                            for &path in &rows[range] {
                                let e = &self.idx.notes[path];
                                let rect = slot(ui, 38.);
                                if ui.rect_contains_pointer(rect) {
                                    ui.painter().rect_filled(rect, 4., HOVER);
                                }
                                line(ui.painter(), rect.left_bottom(), rect.right_bottom(), LINE);
                                let mut r = rect.with_max_x(rect.left() + 260.);
                                let name = click(ui, r, "Open note").on_hover_text(path);
                                text(
                                    &ui.painter().with_clip_rect(r.shrink(4.)),
                                    r.left_center() + vec2(10., 0.),
                                    title(path),
                                    font(16.),
                                    if name.hovered() { MINT } else { TEXT },
                                );
                                if name.clicked() {
                                    open = Some(path.clone());
                                }
                                for k in &v.columns {
                                    r = Rect::from_min_size(r.right_top(), vec2(175., 38.));
                                    line(ui.painter(), r.left_top(), r.left_bottom(), LINE);
                                    let s = value(path, e, k);
                                    if let Some(d) =
                                        b.draft.as_mut().filter(|d| d.path == *path && d.key == *k)
                                    {
                                        visible = true;
                                        let field = ui.place(
                                            r.shrink(2.),
                                            TextEdit::singleline(&mut d.input).id_salt((path, k)),
                                        );
                                        if std::mem::take(&mut d.first) {
                                            field.request_focus();
                                        }
                                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                                            b.draft = None;
                                        } else if field.lost_focus() {
                                            commit = true;
                                        }
                                    } else if e.properties.locked {
                                        ui.place(r, Label::new("   —"))
                                            .on_hover_text("Edit complex YAML in source view");
                                    } else {
                                        let cell = click(ui, r, "Edit property");
                                        #[cfg(test)]
                                        ui.data_mut(|d| {
                                            d.insert_temp(Id::new(("query-cell", path, k)), r)
                                        });
                                        let label = if s.is_empty() { "—" } else { s };
                                        text(
                                            &ui.painter().with_clip_rect(r.shrink(4.)),
                                            r.left_center() + vec2(10., 0.),
                                            label,
                                            font(15.),
                                            if s.is_empty() { DIM } else { BODY },
                                        );
                                        if cell.clicked() {
                                            next = Some(Cell {
                                                path: path.clone(),
                                                key: k.clone(),
                                                original: e.text.clone(),
                                                input: s.into(),
                                                first: true,
                                            });
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                }
                            }
                        });
                });
        });
        if (commit
            || !visible
            || next.is_some()
            || open.is_some()
            || ui.input(|i| i.viewport().close_requested()))
            && let Some(cell) = b.draft.take()
            && let Err(e) = self.write_cell(cell)
        {
            self.error = e.to_string();
        }
        if next.is_some() {
            b.draft = next;
        }
        if before != b.view {
            let save = || -> io::Result<String> {
                let raw = serde_json::to_string_pretty(&b.view)?;
                vault::replace(
                    &vault::checked(&self.prefs.root, &b.path)?,
                    raw.as_bytes(),
                    Some(&b.original),
                )?;
                Ok(raw)
            };
            match save() {
                Ok(raw) => b.original = raw,
                Err(e) => {
                    b.view = before;
                    self.error = format!("Could not save query. {e}")
                }
            }
        }
        self.active_query = Some(b);
        if let Some(path) = open {
            self.open(&path, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_and_order() {
        let mut idx = Index::default();
        for (p, n) in [("Work/A.md", 100), ("Work/Sub/B.md", 2), ("Other.md", 1)] {
            idx.insert(p, format!("---\nviews: {n}\nstatus: Draft\n---\n"));
        }
        let mut v = View {
            folder: "Work".into(),
            filter: "status".into(),
            contains: "RAF".into(),
            ..Default::default()
        };
        v.toggle("views");
        assert_eq!(v.rows(&idx), ["Work/Sub/B.md", "Work/A.md"]);
        v.toggle("views");
        assert_eq!(v.rows(&idx), ["Work/A.md", "Work/Sub/B.md"]);
        v.contains = "Published".into();
        assert!(v.rows(&idx).is_empty());
    }
    #[test]
    fn reject_external_change() {
        let root = tempfile::tempdir().unwrap();
        vault::create(root.path(), "A.md", b"External").unwrap();
        let mut app = App::new(&Context::default(), Some(root.path().to_owned()));
        assert!(
            app.write_cell(Cell {
                path: "A.md".into(),
                key: "status".into(),
                original: "Earlier".into(),
                input: "Done".into(),
                first: false
            })
            .is_err()
        );
        assert_eq!(fs::read(root.path().join("A.md")).unwrap(), b"External");
    }
}
