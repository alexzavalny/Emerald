use super::*;

const PAD: f32 = 12.;
const MENU: f32 = 24.;

pub(super) fn take_paste(ui: &Ui, in_table: bool) -> Option<String> {
    ui.input_mut(|input| {
        let i = input.events.iter().position(|event| {
            let Event::Paste(text) = event else {
                return false;
            };
            if in_table {
                text.contains(['\t', '\n'])
            } else {
                // Leave indented text and fenced Markdown pastes to the block editor.
                text.contains('\t')
                    && !text.lines().all(|line| line.starts_with('\t'))
                    && text.lines().all(|line| line.contains('\t'))
            }
        })?;
        let Event::Paste(data) = input.events.remove(i) else {
            unreachable!()
        };
        Some(data)
    })
}

enum Edit {
    Row(usize),
    Column(usize),
    RemoveRow,
    RemoveColumn,
    Align(&'static str),
    Paste(String),
}

fn alignment(delimiter: &str) -> Align {
    match (delimiter.starts_with(':'), delimiter.ends_with(':')) {
        (true, true) => Align::Center,
        (_, true) => Align::Max,
        _ => Align::Min,
    }
}

fn options(ui: &mut Ui, table: &Table, r: usize, c: usize) -> Option<Edit> {
    ui.set_width(197.);
    let mut edit = None;
    let bar = slot(ui, 34.);
    text(
        ui.painter(),
        bar.left_center() + vec2(10., 0.),
        "Align",
        font(15.),
        color::body(),
    );
    for (n, (name, marker)) in [("Left", "---"), ("Center", ":---:"), ("Right", "---:")]
        .into_iter()
        .enumerate()
    {
        let center = bar.right_center() - vec2(91. - n as f32 * 36., 0.);
        let button = Rect::from_center_size(center, vec2(33., 28.));
        let res = click(ui, button, name).on_hover_text(format!("Align column · {name}"));
        let selected = alignment(&table.delimiters[c]) == alignment(marker);
        if res.hovered() || selected {
            ui.painter().rect_filled(
                button,
                5.,
                if selected {
                    color::active()
                } else {
                    color::hover()
                },
            );
        }
        for y in [-5., 0., 5.] {
            let start = center + vec2(-8., y);
            let short = if y == 0. { 6. } else { 0. };
            let x = start + vec2(n as f32 * short * 0.5, 0.);
            ui.painter().line_segment(
                [x, x + vec2(16. - short, 0.)],
                (
                    1.5,
                    if selected {
                        color::mint()
                    } else {
                        color::body()
                    },
                ),
            );
        }
        if res.clicked() {
            edit = Some(Edit::Align(marker));
        }
    }
    rule(ui, 6.);
    for (name, action) in [
        ("Row above", Edit::Row(r)),
        ("Row below", Edit::Row(r + 1)),
        ("Column left", Edit::Column(c)),
        ("Column right", Edit::Column(c + 1)),
    ] {
        if row(ui, "plus", name, "", false).clicked() {
            edit = Some(action);
        }
    }
    rule(ui, 6.);
    if table.rows.len() > 1 && row(ui, "trash", "Delete row", "", false).clicked() {
        edit = Some(Edit::RemoveRow);
    }
    if table.columns() > 1 && row(ui, "trash", "Delete column", "", false).clicked() {
        edit = Some(Edit::RemoveColumn);
    }
    edit
}

impl Editor {
    fn change_grid(&mut self, i: usize, mut r: usize, mut c: usize, edit: Edit) {
        let b = &self.doc.blocks[i];
        let mut table = b.table.as_deref().unwrap().clone();
        let before = Caret(i, r * table.columns() + c);
        match edit {
            Edit::Row(at) => {
                table.insert_row(at);
                r = at;
            }
            Edit::Column(at) => {
                table.insert_column(at);
                c = at;
            }
            Edit::RemoveRow => {
                table.rows.remove(r);
                r = r.min(table.rows.len() - 1);
            }
            Edit::RemoveColumn => {
                table.remove_column(c);
                c = c.min(table.columns() - 1);
            }
            Edit::Align(marker) => table.delimiters[c] = marker.into(),
            Edit::Paste(data) => table.paste(r, c, &data),
        }
        let next = Caret(i, r * table.columns() + c);
        let block = Block::from_table(b.prefix.clone(), table);
        self.doc.change(i..i + 1, vec![block], before);
        self.modified(next);
    }

    fn leave_grid(&mut self, i: usize) {
        if self.visible_blocks().contains(&(i + 1))
            && self.doc.blocks[i + 1].kind() == Kind::Text
            && self.doc.blocks[i + 1].text.is_empty()
        {
            self.focus(Caret(i + 1, 0));
        } else {
            self.insert_blank(i + 1);
        }
    }

    fn grid_keys(&mut self, ui: &Ui, id: Id, i: usize, table: &Table) -> bool {
        let pos = self.caret.1;
        let n = table.columns();
        let (r, c) = (pos / n, pos % n);
        let len = table.rows.len() * n;
        if let Some(data) = take_paste(ui, true) {
            self.change_grid(i, r, c, Edit::Paste(data));
            return true;
        }
        if key(ui, Modifiers::COMMAND, Key::Enter) {
            self.leave_grid(i);
            return true;
        }
        let up = key(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowUp);
        let down = key(ui, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowDown);
        if up || down {
            self.move_by_key(i, up, pos);
            return true;
        }

        let sel = TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range());
        let next = if key(ui, Modifiers::SHIFT, Key::Tab) {
            pos.checked_sub(1)
        } else if key(ui, Modifiers::NONE, Key::Tab) {
            Some(pos + 1)
        } else if key(ui, Modifiers::SHIFT, Key::Enter) || key(ui, Modifiers::NONE, Key::ArrowUp) {
            pos.checked_sub(n)
        } else if key(ui, Modifiers::NONE, Key::Enter) {
            Some(pos + n)
        } else if key(ui, Modifiers::NONE, Key::ArrowDown) {
            if pos + n >= len {
                if self.next_visible(i) < self.visible_blocks().end {
                    self.focus(Caret(self.next_visible(i), 0));
                }
                return true;
            }
            Some(pos + n)
        } else if sel.is_some_and(|s| s.is_empty() && s.primary.index == 0)
            && key(ui, Modifiers::NONE, Key::ArrowLeft)
        {
            pos.checked_sub(1)
        } else if pos + 1 < len
            && sel.is_some_and(|s| {
                s.is_empty()
                    && s.primary.index
                        == Inline::cell(&table.rows[r][c], f32::INFINITY, r == 0).len()
            })
            && key(ui, Modifiers::NONE, Key::ArrowRight)
        {
            Some(pos + 1)
        } else {
            return false;
        };

        match next {
            None if i > self.visible_blocks().start => {
                self.focus(Caret(self.previous_visible(i), usize::MAX))
            }
            None => {}
            Some(next) if next < len => self.focus(Caret(i, next)),
            Some(next) => {
                self.change_grid(i, r, c, Edit::Row(table.rows.len()));
                self.focus(Caret(i, next));
            }
        }
        true
    }

    pub(super) fn grid(&mut self, ui: &mut Ui, i: usize, focused: bool) {
        let table = self.doc.blocks[i].table.clone().unwrap();
        let cols = table.columns();
        let active = (self.active == Some(i)).then_some(self.caret.1);
        let id = ui.make_persistent_id(("cell", self.serial, active));
        if let Some(pos) = active {
            if focused {
                self.doc.end_typing();
                let len = Inline::cell(
                    &table.rows[pos / cols][pos % cols],
                    f32::INFINITY,
                    pos < cols,
                )
                .len();
                select(
                    ui.ctx(),
                    id,
                    self.cell_cursor.take().map_or(0..len, |x| x..x),
                );
            }
            if ui.memory(|m| m.has_focus(id)) {
                self.stage_input(ui.ctx());
                if self.grid_keys(ui, id, i, &table) {
                    ui.ctx().request_discard("Table keyboard action");
                    return;
                }
            }
        }
        let width = ui.available_width();
        let cell_width = (width / cols as f32).max(148.);
        let content_width = cell_width - PAD - MENU - 4.;
        let mut edit = None;
        let mut frame = None;
        let grid = ScrollArea::horizontal()
            .id_salt("table")
            .animated(false)
            .show(ui, |ui| {
                let origin = ui.cursor().min;
                let grid_width = cell_width * cols as f32;
                for (r, values) in table.rows.iter().enumerate() {
                    let header = r == 0;
                    let mut height = if header { 43.0_f32 } else { 40.0_f32 };
                    let cells: Vec<_> = values
                        .iter()
                        .map(|value| {
                            let inline = Inline::cell(value, content_width, header);
                            let galley = ui.fonts_mut(|f| f.layout_job(inline.job.clone()));
                            height = height.max(galley.size().y + 16.);
                            (inline, galley)
                        })
                        .collect();
                    let rect = ui.allocate_space(vec2(grid_width, height)).1;
                    if !ui.is_rect_visible(rect) && active.is_none_or(|pos| pos / cols != r) {
                        continue;
                    }
                    if header {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius {
                                nw: 7,
                                ne: 7,
                                ..Default::default()
                            },
                            color::shade(0x21312f, 0xe9f5f0),
                        );
                    } else {
                        line(
                            ui.painter(),
                            rect.left_top(),
                            rect.right_top(),
                            color::border(),
                        );
                    }
                    for (c, (inline, galley)) in cells.into_iter().enumerate() {
                        let pos = r * cols + c;
                        let selected = active == Some(pos);
                        let cell = Rect::from_min_size(
                            rect.min + vec2(c as f32 * cell_width, 0.),
                            vec2(cell_width, height),
                        );
                        if !selected && !ui.is_rect_visible(cell) {
                            continue;
                        }
                        if selected {
                            frame = Some(cell);
                            if focused {
                                ui.scroll_to_rect(cell, None);
                            }
                        }
                        let view = Cell {
                            table: &table,
                            i,
                            r,
                            c,
                            cell,
                        };
                        if let Some(action) =
                            view.show(ui, self, selected.then_some(id), inline, galley)
                        {
                            edit = Some((r, c, action));
                        }
                    }
                }
                let bounds = Rect::from_min_max(origin, ui.min_rect().max);
                ui.painter()
                    .rect_stroke(bounds, 7., (1., color::border()), StrokeKind::Inside);
                if let Some(cell) = frame {
                    ui.painter()
                        .rect_stroke(cell, 5., (1.5, color::mint()), StrokeKind::Inside);
                }
                if grid_width > width + 1. {
                    ui.add_space(8.);
                }
            });

        ui.add_space(4.);
        let bar = slot(ui, 30.);
        if focused && let Some(cell) = frame {
            // The inner scroll area handles horizontal motion. Scroll the note as well.
            let table_rect = grid.inner_rect.union(bar);
            let visible = if table_rect.height() + 12. < ui.clip_rect().height() {
                table_rect
            } else {
                cell
            };
            ui.scroll_to_rect(visible.expand2(vec2(0., 6.)), None);
        }
        for (x, w, name, action) in [
            (0., 71., "Row", Edit::Row(table.rows.len())),
            (74., 98., "Column", Edit::Column(cols)),
        ] {
            let button = Rect::from_min_size(bar.min + vec2(x, 0.), vec2(w, bar.height()));
            let res = click(ui, button, &format!("Add {name}"));
            if res.hovered() {
                ui.painter().rect_filled(button, 6., color::active());
            }
            let color = if res.hovered() {
                color::mint()
            } else {
                color::muted()
            };
            icon(
                ui.painter(),
                button.left_center() + vec2(16., 0.),
                16.,
                color,
                "plus",
            );
            text(
                ui.painter(),
                button.left_center() + vec2(29., 0.),
                name,
                font(14.),
                color,
            );
            if res.clicked() {
                edit = Some((0, 0, action));
            }
        }
        if active.is_some() && width >= 325. {
            if width > 560. {
                ui.painter().text(
                    bar.right_center() - vec2(154., 0.),
                    Align2::RIGHT_CENTER,
                    "Tab  next cell     Enter  down",
                    font(13.),
                    color::dim(),
                );
            }
            let button = bar.with_min_x(bar.right() - 142.);
            let res = click(ui, button, "Exit table");
            if res.hovered() {
                ui.painter().rect_filled(button, 6., color::hover());
            }
            ui.painter().text(
                button.center(),
                Align2::CENTER_CENTER,
                "Exit table   ⌘ Enter",
                font(14.),
                if res.hovered() {
                    color::text()
                } else {
                    color::muted()
                },
            );
            if res.clicked() {
                self.leave_grid(i);
            }
        }
        if let Some((r, c, action)) = edit {
            self.change_grid(i, r, c, action);
            ui.ctx().request_discard("Edit table");
        }
    }
}

struct Cell<'a> {
    table: &'a Table,
    i: usize,
    r: usize,
    c: usize,
    cell: Rect,
}

impl Cell<'_> {
    fn show(
        &self,
        ui: &mut Ui,
        editor: &mut Editor,
        input: Option<Id>,
        inline: Inline,
        galley: std::sync::Arc<Galley>,
    ) -> Option<Edit> {
        let Self {
            table,
            i,
            r,
            c,
            cell,
        } = *self;
        let pos = r * table.columns() + c;
        let selected = input.is_some();
        let header = r == 0;
        let value = &table.rows[r][c];

        let over = ui.rect_contains_pointer(cell);
        if selected || over {
            ui.painter().rect_filled(
                cell.shrink(1.),
                4.,
                if selected {
                    color::active()
                } else {
                    color::hover()
                },
            );
        }
        if c != 0 {
            line(
                ui.painter(),
                cell.left_top(),
                cell.left_bottom(),
                color::border(),
            );
        }
        let align = alignment(&table.delimiters[c]);
        let inner = cell
            .shrink2(vec2(PAD, 8.))
            .with_max_x(cell.right() - MENU - 4.);

        let res = if let Some(id) = input {
            let mut text = inline.job.text.clone();
            let mut area = ui.new_child(UiBuilder::new().max_rect(inner));
            let hint = if header && value.is_empty() {
                format!("Column {}", c + 1)
            } else {
                String::new()
            };
            let out = TextEdit::multiline(&mut text)
                .id(id)
                .hint_text(RichText::new(hint).font(font(16.)).color(color::muted()))
                .frame(false)
                .margin(0)
                .desired_rows(1)
                .min_size(inner.size())
                .desired_width(inner.width())
                .horizontal_align(align)
                .vertical_align(Align::Center)
                .font(if header { bold(16.) } else { font(16.) })
                .text_color(color::text())
                .lock_focus(true)
                .return_key(None)
                .show(&mut area);
            if out.response.changed() {
                let mut changed = table.clone();
                let cursor = out.cursor_range.map_or(0, |r| r.primary.index);
                changed.rows[r][c] = inline.edited(value, &text, cursor);
                let block = Block::from_table(editor.doc.blocks[i].prefix.clone(), changed);
                editor.doc.edit(i, block, pos);
                editor.changed = true;
                ui.ctx().request_repaint();
            }
            if !out.response.has_focus() {
                editor.active = None;
            }
            out.response
        } else {
            let res = ui.interact(cell, ui.id().with(("preview", pos)), Sense::click());
            res.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!("Row {}, column {} · {}", r + 1, c + 1, value),
                )
            });
            let anchor =
                Align2([align, Align::Center]).align_size_within_rect(galley.size(), inner);
            let pointer = res
                .hover_pos()
                .or(res.interact_pointer_pos())
                .unwrap_or(cell.min);
            let at = galley.cursor_from_pos(pointer - anchor.min).index;
            let (_, link) = inline.hit(at);
            let link = link.filter(|_| anchor.contains(pointer));
            if res.hovered() {
                ui.ctx().set_cursor_icon(if link.is_some() {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Text
                });
            }
            if res.clicked() {
                if let Some(link) = link {
                    editor.action = Some(Action::Link(link.into()));
                } else {
                    editor.focus(Caret(i, pos));
                    editor.cell_cursor = Some(at);
                }
            }
            if header && value.is_empty() {
                text(
                    ui.painter(),
                    inner.left_center(),
                    &format!("Column {}", c + 1),
                    font(16.),
                    color::muted(),
                );
            } else {
                ui.painter().galley(anchor.min, galley, color::body());
            }
            res
        };
        self.menu(ui, selected, res.secondary_clicked())
    }

    fn menu(&self, ui: &mut Ui, selected: bool, secondary: bool) -> Option<Edit> {
        let Self {
            table, r, c, cell, ..
        } = *self;
        let mut edit = None;
        let mid = pos2(cell.right() - 15., cell.top() + 20.);
        let button = Rect::from_center_size(mid, vec2(23., 26.));
        let menu = ui
            .interact(button, ui.id().with(("options", r, c)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Row and column options");
        menu.widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Button,
                true,
                format!("Options for row {}, column {}", r + 1, c + 1),
            )
        });
        let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&menu));
        if selected || ui.rect_contains_pointer(cell) || open {
            if menu.hovered() || open {
                ui.painter().rect_filled(button, 5., color::line());
            }
            icon(
                ui.painter(),
                mid,
                16.,
                if selected || open {
                    color::mint()
                } else {
                    color::muted()
                },
                "down",
            );
        }
        if open || menu.clicked() || secondary {
            Popup::from_response(&menu)
                .open_memory((menu.clicked() || secondary).then_some(SetOpenCommand::Toggle))
                .frame(popup())
                .width(210.)
                .show(|ui| {
                    if let Some(action) = options(ui, table, r, c) {
                        edit = Some(action);
                        ui.close();
                    }
                });
        }

        edit
    }
}
