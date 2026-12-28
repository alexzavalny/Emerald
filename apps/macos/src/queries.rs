use super::*;
use std::io;

use emerald_core::query::{ANY, View, keys, value};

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
        let view = View {
            columns: keys(&self.idx).into_iter().take(5).collect(),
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
                ui.label(
                    RichText::new(title(&b.path))
                        .font(bold(30.))
                        .color(color::text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let new = ui.add(
                        Button::new(RichText::new("+ New note").size(14.).color(color::mint()))
                            .fill(color::surface())
                            .stroke(Stroke::new(1.0_f32, color::line()))
                            .corner_radius(8)
                            .min_size(vec2(0., 32.)),
                    );
                    let menu = Popup::from_toggle_button_response(&new)
                        .frame(popup().inner_margin(12))
                        .width(300.)
                        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
                    menu.show(|ui| {
                        ui.set_width(276.);
                        ui.spacing_mut().item_spacing.y = 10.;
                        let field = input(
                            ui,
                            TextEdit::singleline(&mut b.new_name)
                                .hint_text(RichText::new("Note name").color(color::muted())),
                        );
                        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if ui.memory(|m| m.focused().is_none()) {
                            field.request_focus();
                        }
                        let create = ui
                            .vertical_centered_justified(|ui| primary(ui, "Create"))
                            .inner;
                        if create.clicked() || enter {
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
                                    if b.view.filters().next().is_some() {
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
            let toolbar = ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                // One height for every control keeps the row aligned.
                ui.spacing_mut().interact_size.y = 32.;
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Button, font(14.));
                let w = &mut ui.visuals_mut().widgets;
                for w in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                    w.corner_radius = 8.into();
                    w.expansion = 0.;
                    w.weak_bg_fill = color::surface();
                    w.bg_stroke = Stroke::new(1.0_f32, color::line());
                }
                w.hovered.weak_bg_fill = color::hover();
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
                let extra = !v.more.is_empty();
                let mut remove = None;
                for (i, (filter, contains)) in std::iter::once((&mut v.filter, &mut v.contains))
                    .chain(v.more.iter_mut().map(|(k, q)| (k, q)))
                    .enumerate()
                {
                    // A fixed box keeps the field picker and its text together when the row wraps.
                    let (r, _) = ui.allocate_exact_size(vec2(320., 32.), Sense::hover());
                    ui.painter()
                        .rect(r, 8, color::side(), (1., color::line()), StrokeKind::Inside);
                    let mut group = ui.new_child(
                        UiBuilder::new()
                            .id_salt(("filter", i))
                            .max_rect(r)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    group.scope(|ui| {
                        let w = &mut ui.visuals_mut().widgets;
                        for w in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                            w.weak_bg_fill = Color32::TRANSPARENT;
                            w.bg_stroke = Stroke::NONE;
                        }
                        ComboBox::from_id_salt("filter")
                            .width(110.)
                            .truncate()
                            .selected_text(match filter.as_str() {
                                "" => "Name",
                                ANY => "Any property",
                                k => k,
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(filter, String::new(), "Name");
                                ui.selectable_value(filter, ANY.into(), "Any property");
                                let mut keys = keys(&self.idx);
                                keys.extend(v.columns.iter().cloned());
                                for k in keys {
                                    ui.selectable_value(filter, k.clone(), k);
                                }
                            });
                    });
                    let x = r.left() + 118.;
                    line(
                        ui.painter(),
                        pos2(x, r.top()),
                        pos2(x, r.bottom()),
                        color::line(),
                    );
                    group.place(
                        Rect::from_min_max(
                            pos2(x + 10., r.top()),
                            r.right_bottom() - vec2(32., 0.),
                        ),
                        TextEdit::singleline(contains)
                            .hint_text(RichText::new("Contains…").color(color::muted()))
                            .font(font(14.))
                            .vertical_align(Align::Center)
                            .frame(false)
                            .margin(0),
                    );
                    if (extra || !contains.is_empty())
                        && tool(
                            &mut group,
                            r.right_center() - vec2(17., 0.),
                            "close",
                            if extra {
                                "Remove filter"
                            } else {
                                "Clear filter"
                            },
                            color::muted(),
                        )
                        .clicked()
                    {
                        remove = Some(i);
                    }
                }
                match remove {
                    Some(0) if extra => (v.filter, v.contains) = v.more.remove(0),
                    Some(0) => v.contains.clear(),
                    Some(i) => {
                        v.more.remove(i - 1);
                    }
                    None => {}
                }
                if ui.button("+ Filter").clicked() {
                    v.more.push((ANY.into(), String::new()));
                }
                let columns = ui.button("Columns");
                Popup::from_toggle_button_response(&columns)
                    .frame(popup().inner_margin(12))
                    .width(300.)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_width(276.);
                        ui.spacing_mut().item_spacing.y = 6.;
                        let mut keys = keys(&self.idx);
                        keys.extend(v.columns.iter().cloned());
                        let has_keys = !keys.is_empty();
                        for k in keys {
                            let mut on = v.columns.contains(&k);
                            if ui.checkbox(&mut on, &k).changed() {
                                if on {
                                    v.columns.push(k)
                                } else {
                                    v.columns.retain(|c| c != &k);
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
                let rows = v.rows(&self.idx);
                let noun = if rows.len() == 1 { "note" } else { "notes" };
                ui.add_space(4.);
                ui.label(
                    RichText::new(format!("{} {noun}", rows.len()))
                        .size(14.)
                        .color(color::muted()),
                );
                rows
            });
            let rows = toolbar.inner;
            ui.add_space(18.);
            // Stretch the columns to fill the pane. Scroll sideways once they no longer fit.
            let width = 260. + v.columns.len() as f32 * 175.;
            let scale = ((ui.available_width() - 1.) / width).max(1.);
            let (width, name_width, column) = (width * scale, 260. * scale, 175. * scale);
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
                            let w = if key.is_empty() { name_width } else { column };
                            let (r, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
                            let head = click(ui, r, &format!("Sort by {label}"));
                            text(
                                &ui.painter().with_clip_rect(r.shrink(4.)),
                                r.left_center() + vec2(10., 0.),
                                &format!("{label}{arrow}"),
                                bold(13.),
                                if v.sort == key {
                                    color::mint()
                                } else if head.hovered() {
                                    color::text()
                                } else {
                                    color::muted()
                                },
                            );
                            if head.clicked() {
                                sort = Some(key.to_owned())
                            }
                        }
                    });
                    rule(ui, 0.);
                    if let Some(k) = sort {
                        v.toggle(&k)
                    }
                    if rows.is_empty() {
                        ui.add_space(24.);
                        ui.colored_label(
                            color::muted(),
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
                                    ui.painter().rect_filled(rect, 4., color::hover());
                                }
                                line(
                                    ui.painter(),
                                    rect.left_bottom(),
                                    rect.right_bottom(),
                                    color::line(),
                                );
                                let mut r = rect.with_max_x(rect.left() + name_width);
                                let name = click(ui, r, "Open note").on_hover_text(path);
                                icon(
                                    ui.painter(),
                                    r.left_center() + vec2(18., 0.),
                                    16.,
                                    if name.hovered() {
                                        color::mint()
                                    } else {
                                        color::dim()
                                    },
                                    "file",
                                );
                                text(
                                    &ui.painter().with_clip_rect(r.shrink(4.)),
                                    r.left_center() + vec2(34., 0.),
                                    title(path),
                                    font(16.),
                                    if name.hovered() {
                                        color::mint()
                                    } else {
                                        color::text()
                                    },
                                );
                                if name.clicked() {
                                    open = Some(path.clone());
                                }
                                for k in &v.columns {
                                    r = Rect::from_min_size(r.right_top(), vec2(column, 38.));
                                    let s = value(path, e, k);
                                    if let Some(d) =
                                        b.draft.as_mut().filter(|d| d.path == *path && d.key == *k)
                                    {
                                        visible = true;
                                        let field = ui.place(
                                            r.shrink(2.),
                                            TextEdit::singleline(&mut d.input)
                                                .id_salt((path, k))
                                                .font(font(15.))
                                                .vertical_align(Align::Center)
                                                .margin(Margin::symmetric(8, 0)),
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
                                        if cell.hovered() {
                                            ui.painter().rect_stroke(
                                                r.shrink(2.),
                                                4,
                                                (1., color::shade(0x414852, 0xb3bdc7)),
                                                StrokeKind::Inside,
                                            );
                                        }
                                        let label = if s.is_empty() { "—" } else { s };
                                        text(
                                            &ui.painter().with_clip_rect(r.shrink(4.)),
                                            r.left_center() + vec2(10., 0.),
                                            label,
                                            font(15.),
                                            if s.is_empty() {
                                                color::dim()
                                            } else {
                                                color::body()
                                            },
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
        idx.insert("Work/C.md", "---\nplace: Riga\n---\n".into());
        v.filter = ANY.into();
        for q in ["PLAC", "riga"] {
            v.contains = q.into();
            assert_eq!(v.rows(&idx), ["Work/C.md"]);
        }
        // Every filter must match, and one without text is ignored.
        v.contains = "draft".into();
        v.more = vec![("views".into(), "100".into()), ("".into(), "".into())];
        assert_eq!(v.rows(&idx), ["Work/A.md"]);
        v.more[1].1 = "b".into();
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
