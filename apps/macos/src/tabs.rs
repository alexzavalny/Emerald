use super::*;

impl App {
    pub(super) fn tab_strip(&mut self, ui: &mut Ui, rect: Rect) {
        let count = self.prefs.tabs.len();
        let current = self.active_tab().unwrap_or(0);
        let room = rect.width() - 34.;
        let overflow = count as f32 * 128. > room;
        let room = if overflow { room - 32. } else { room };
        let visible = count.min((room / 128.).floor().max(1.) as usize);
        // Keep the tabs in place when switching within the visible group.
        let id = ui.id().with("first tab");
        let first = ui.data_mut(|data| {
            let start = data.get_temp_mut_or_default::<usize>(id);
            *start = (*start)
                .min(current)
                .min(count - visible)
                .max((current + 1).saturating_sub(visible).min(count));
            *start
        });
        let width = (room / visible.max(1) as f32).min(202.);
        let mut select = None;
        let mut close = None;
        let mut x = rect.left();
        for i in first..first + visible {
            let path = &self.prefs.tabs[i];
            let active = i == current;
            let r = Rect::from_min_size(pos2(x, rect.center().y - 17.), vec2(width - 4., 34.));
            let cross = Rect::from_center_size(r.right_center() - vec2(16., 0.), vec2(22., 22.));
            let tab = click(ui, r.with_max_x(cross.left()), path).on_hover_text(path);
            let remove = click(ui, cross, "Close tab").on_hover_text("Close tab  ⌘ W");
            let hovered = tab.hovered() || remove.hovered();
            if active || hovered {
                ui.painter().rect_filled(
                    r,
                    7.,
                    if active {
                        color::active()
                    } else {
                        color::hover()
                    },
                );
            }
            let color = if active {
                color::mint()
            } else if hovered {
                color::text()
            } else {
                color::body()
            };
            icon(
                ui.painter(),
                r.left_center() + vec2(17., 0.),
                16.,
                if active {
                    color::mint()
                } else {
                    color::muted()
                },
                "file",
            );
            let label = self.idx.link_name(path);
            let mut job = text::LayoutJob::simple_singleline(
                label.to_owned(),
                if active { bold(14.) } else { font(14.) },
                color,
            );
            job.wrap = text::TextWrapping::truncate_at_width(r.width() - 59.);
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(
                r.left_center() + vec2(31., -galley.size().y / 2.),
                galley,
                color,
            );
            if remove.hovered() {
                ui.painter()
                    .rect_filled(cross, 5., color::text().gamma_multiply(0.1));
            }
            if active || hovered {
                icon(
                    ui.painter(),
                    cross.center(),
                    14.,
                    if remove.hovered() {
                        color::text()
                    } else {
                        color::muted()
                    },
                    "close",
                );
            }
            if tab.clicked() {
                select = Some(i);
            } else if remove.clicked() || tab.middle_clicked() {
                close = Some(i);
            }
            x += width;
        }
        if overflow {
            let more = tool(
                ui,
                pos2(x + 14., rect.center().y),
                "down",
                "All open tabs",
                color::body(),
            );
            Popup::from_toggle_button_response(&more)
                .frame(popup())
                .show(|ui| {
                    ui.set_width(288.);
                    ScrollArea::vertical().max_height(340.).show(ui, |ui| {
                        for (i, path) in self.prefs.tabs.iter().enumerate() {
                            if row(ui, "file", path, "", i == current).clicked() {
                                select = Some(i);
                            }
                        }
                    });
                });
            x += 32.;
        }
        if tool(
            ui,
            pos2(x + 15., rect.center().y),
            "plus",
            "Open or create a note in a tab  ⌘ K",
            color::muted(),
        )
        .clicked()
        {
            self.prompt(Dialog::Search, "");
        }
        if let Some(i) = select {
            self.select_tab(i);
        } else if let Some(i) = close {
            self.close_tab(i);
        }
    }

    pub(super) fn remember_folds(&mut self) {
        let path = &self.prefs.current;
        if path.is_empty() || !self.prefs.tabs.contains(path) || self.idx.notes.is_empty() {
            return;
        }
        let folds = self.editor.doc.folds();
        if folds.is_empty() {
            self.prefs.folds.remove(path);
        } else {
            self.prefs.folds.insert(path.clone(), folds);
        }
    }

    fn active_tab(&self) -> Option<usize> {
        self.prefs
            .tabs
            .iter()
            .position(|p| p == &self.prefs.current)
    }

    fn select_tab(&mut self, index: usize) {
        if let Some(path) = self.prefs.tabs.get(index).cloned() {
            self.open(&path, true);
        }
    }

    fn close_tab(&mut self, index: usize) {
        let Some(path) = self.prefs.tabs.get(index).cloned() else {
            return;
        };
        if path == self.prefs.current {
            if !self.save() {
                return;
            }
            self.remember_folds();
        }
        self.forget_tab(&path);
    }

    pub(super) fn forget_tab(&mut self, path: &str) {
        let Some(index) = self.prefs.tabs.iter().position(|p| p == path) else {
            return;
        };
        self.prefs.tabs.remove(index);
        self.parked.remove(path);
        self.back.retain(|p| p != path);
        self.forward.retain(|p| p != path);
        if path == self.prefs.current {
            self.clear_note();
            self.prefs.closed_all = self.prefs.tabs.is_empty();
            while let Some(next) = self
                .prefs
                .tabs
                .get(index)
                .or_else(|| self.prefs.tabs.last())
                .cloned()
            {
                if self.open(&next, false) {
                    return;
                }
                // This file may have been removed outside Emerald since the scan.
                self.prefs.tabs.retain(|p| p != &next);
                self.parked.remove(&next);
            }
            self.connections();
        }
    }

    pub(super) fn tab_shortcuts(&mut self, ctx: &Context) -> bool {
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::COMMAND, Key::W) {
            if self.active_query.take().is_some() {
                return true;
            }
            if self.graph {
                self.toggle_graph();
            } else if let Some(i) = self.active_tab() {
                self.close_tab(i);
            }
            return true;
        }
        let Some(current) = self.active_tab() else {
            return false;
        };
        let len = self.prefs.tabs.len();
        if pressed(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
            self.select_tab((current + len - 1) % len);
        } else if pressed(Modifiers::CTRL, Key::Tab) {
            self.select_tab((current + 1) % len);
        } else if let Some(index) = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .into_iter()
        .position(|k| pressed(Modifiers::COMMAND, k))
        {
            self.select_tab(index);
        } else {
            return false;
        }
        true
    }
}
