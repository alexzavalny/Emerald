use super::*;
use crate::document::Kind;

fn section(ui: &mut Ui, label: &str) -> Rect {
    let r = slot(ui, 31.);
    text(
        ui.painter(),
        r.left_center() + vec2(10., 0.),
        label,
        bold(13.),
        color::muted(),
    );
    r
}
fn child(ui: &mut Ui, key: &str, r: Rect) -> Ui {
    let mut area = ui.new_child(
        UiBuilder::new()
            .id_salt(key)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    area.set_clip_rect(r);
    area
}
fn drag(ui: &mut Ui, r: Rect) {
    let res = ui.interact(r, ui.id().with("drag"), Sense::drag());
    if res.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}
fn button(ui: &mut Ui, r: Rect, label: &str, color: Color32) -> bool {
    let res = click(ui, r, label);
    ui.painter().rect_filled(
        r,
        7.,
        if res.hovered() {
            color.gamma_multiply(0.87)
        } else {
            color
        },
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        bold(16.),
        if color == color::hover() {
            color::text()
        } else {
            color::side()
        },
    );
    res.clicked()
}

impl App {
    pub fn shell(&mut self, ctx: &Context) {
        self.live.poll();
        CentralPanel::default()
            .frame(Frame::new().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let mut r = ui.max_rect();
                let time = ui.style().animation_time * 2.;
                let slide = |key: &'static str, open| {
                    ctx.animate_bool_with_time_and_easing(
                        key.into(),
                        open,
                        time,
                        emath::easing::cubic_out,
                    )
                };
                let left_width = if r.width() > 1100. { 242. } else { 216. };
                // Width right of the sidebar once the slide ends.
                let mut room = r.width();
                if !self.prefs.hide_left {
                    room -= left_width + 1.;
                }
                let details = !self.prefs.hide_right && room >= 750.;
                let side_width = if room >= 1000. { 254. } else { 224. };
                let left_shown = slide("slide sidebar", !self.prefs.hide_left);
                let side_shown = slide("slide details", details);
                if left_shown > 0. {
                    let left = Rect::from_min_size(
                        r.min - vec2(left_width * (1. - left_shown), 0.),
                        vec2(left_width, r.height()),
                    );
                    let fill = if self.prefs.solid_sidebar {
                        color::side()
                    } else {
                        color::side().gamma_multiply(0.55)
                    };
                    ui.painter().rect_filled(left, 0., fill);
                    self.sidebar(&mut child(ui, "sidebar", left));
                    r.min.x = left.right();
                }
                ui.painter().rect_filled(r, 0., color::bg());
                if left_shown > 0. {
                    line(ui.painter(), r.left_top(), r.left_bottom(), color::line());
                    r.min.x += 1.;
                }
                let top = r.with_max_y(r.top() + 50.);
                self.toolbar(&mut child(ui, "bar", top), left_shown);
                line(
                    ui.painter(),
                    top.left_bottom(),
                    top.right_bottom(),
                    color::line(),
                );
                r.min.y = top.bottom() + 1.;
                if !self.error.is_empty() && self.dialog.is_none() {
                    let bar = r.with_max_y(r.top() + 38.);
                    ui.painter()
                        .rect_filled(bar, 0., color::shade(0x392327, 0xfbe6e4));
                    let right = bar.right_center();
                    let end = if self.failed {
                        right.x - 193.
                    } else {
                        right.x - 45.
                    };
                    text(
                        &ui.painter().with_clip_rect(bar.with_max_x(end)),
                        bar.left_center() + vec2(14., 0.),
                        &self.error,
                        font(15.),
                        color::red(),
                    );
                    if self.failed {
                        if button(
                            ui,
                            Rect::from_center_size(right - vec2(132., 0.), vec2(101., 28.)),
                            "Save copy",
                            color::mint(),
                        ) {
                            self.prompt(Dialog::Copy, "");
                        }
                        if button(
                            ui,
                            Rect::from_center_size(right - vec2(41., 0.), vec2(72., 28.)),
                            "Reload",
                            color::hover(),
                        ) {
                            self.prompt(Dialog::Reload, "");
                        }
                    } else if tool(
                        ui,
                        right - vec2(20., 0.),
                        "close",
                        "Dismiss",
                        color::muted(),
                    )
                    .clicked()
                    {
                        self.error.clear();
                    }
                    r.min.y += 38.;
                }
                if self.active_query.is_some() {
                    self.show_query(&mut child(ui, "query", r.shrink2(vec2(26., 20.))));
                    return;
                }
                if (!self.graph && self.prefs.current.is_empty()) || self.idx.notes.is_empty() {
                    let center = r.center();
                    ui.painter().text(
                        center - vec2(0., 16.),
                        Align2::CENTER_CENTER,
                        if self.scan.is_some() {
                            "Opening vault…"
                        } else if !self.idx.notes.is_empty() {
                            "Open a note"
                        } else {
                            "Your vault is empty"
                        },
                        bold(26.),
                        color::text(),
                    );
                    if self.scan.is_none() && !self.idx.notes.is_empty() {
                        if button(
                            ui,
                            Rect::from_center_size(center + vec2(0., 38.), vec2(188., 39.)),
                            "Search notes   ⌘ K",
                            color::mint(),
                        ) {
                            self.prompt(Dialog::Search, "");
                        }
                    } else if self.scan.is_none()
                        && button(
                            ui,
                            Rect::from_center_size(center + vec2(0., 38.), vec2(148., 39.)),
                            "New note",
                            color::mint(),
                        )
                    {
                        self.prompt(Dialog::New, "")
                    }
                    return;
                }
                let status = r.with_min_y(r.bottom() - 31.);
                r.max.y -= 32.;
                self.status(&mut child(ui, "status", status));
                if self.graph {
                    let mut g = child(ui, "graph", r);
                    if let Some(path) = self.graph_view.draw(&mut g, r, true) {
                        self.open(&path, true);
                    }
                    return;
                }
                let side_now =
                    ctx.animate_value_with_time("details width".into(), side_width, time);
                if side_shown > 0. {
                    let side = Rect::from_min_size(
                        pos2(r.right() - side_now * side_shown, r.top()),
                        vec2(side_now, r.height()),
                    );
                    ui.painter()
                        .rect_filled(side, 0., color::shade(0x15181d, 0xfafbfc));
                    self.inspector(&mut child(ui, "inspector", side));
                    line(
                        ui.painter(),
                        side.left_top(),
                        side.left_bottom(),
                        color::line(),
                    );
                    r.max.x = side.min.x - 1.;
                }
                if self.editor.jump.is_some() && self.editor.source.is_some() {
                    self.editor.toggle_source();
                }
                // The note takes its final width at once, so text wraps once instead of on every frame.
                if details {
                    room -= side_width + 1.;
                }
                let note = Rect::from_min_size(
                    pos2((r.center().x - room / 2.).round(), r.top()),
                    vec2(room, r.height()),
                );
                let mut edit = child(ui, "note", note);
                edit.set_clip_rect(r);
                if let Some(a) = self.editor.show(
                    &mut edit,
                    &self.prefs.root,
                    &self.prefs.current,
                    &self.idx,
                    &mut self.live,
                ) {
                    match a {
                        Action::PickLive(i, provider) => {
                            self.picker = Some(live::Picker::new(
                                provider,
                                &self.prefs.current,
                                i,
                                &self.editor.doc.blocks[i],
                            ));
                            if !self.live.ready(provider) {
                                self.ai = Some(ai::Panel::movie_settings());
                            }
                        }
                        Action::MovieSettings => self.ai = Some(ai::Panel::movie_settings()),
                        Action::Generate(i) => {
                            self.ai = Some(ai::Panel::generate(
                                &self.prefs.current,
                                i,
                                &self.editor.doc.blocks[i],
                            ))
                        }
                        Action::Link(s) => self.follow(ctx, s),
                        Action::Rename => self.prompt(Dialog::Rename, ""),
                        Action::PickImage(range) => {
                            if let Some(file) = rfd::FileDialog::new()
                                .set_title("Choose an image")
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                .pick_file()
                                && let Err(e) = self.editor.insert_image(
                                    ctx,
                                    &self.prefs.root,
                                    &self.prefs.current,
                                    range,
                                    &file,
                                )
                            {
                                self.error = format!("Couldn’t add image. {e}");
                            }
                        }
                    }
                }
            });
        if let Some(panel) = &mut self.ai {
            if panel.show(ctx, &mut self.prefs, &mut self.editor, &mut self.live) {
                self.ai = None;
            }
        } else if let Some(picker) = &mut self.picker {
            if !self.live.ready(picker.provider)
                || picker.show(ctx, &mut self.live, &self.prefs.current, &mut self.editor)
            {
                self.picker = None;
            }
        } else if let Some(d) = self.dialog {
            self.modal(ctx, d);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let top = slot(ui, 41.);
        drag(ui, top);
        if tool(
            ui,
            top.right_center() - vec2(26., 0.),
            "side",
            "Hide sidebar",
            color::muted(),
        )
        .clicked()
        {
            self.prefs.hide_left = true;
        }
        let mut content = r.shrink2(vec2(12., 0.));
        content.min.y = top.bottom() + 10.;
        content.max.y -= 55.;
        let mut body = child(ui, "list", content);
        let new = slot(&mut body, 38.);
        let res = click(&mut body, new, "New note");
        body.painter().rect_filled(
            new,
            8.,
            if res.hovered() {
                color::shade(0x7be9be, 0x096a4b)
            } else {
                color::mint()
            },
        );
        icon(
            body.painter(),
            new.left_center() + vec2(20., 0.),
            19.,
            color::side(),
            "plus",
        );
        text(
            body.painter(),
            new.left_center() + vec2(38., 0.),
            "New note",
            bold(16.),
            color::side(),
        );
        body.painter().text(
            new.right_center() - vec2(12., 0.),
            Align2::RIGHT_CENTER,
            "⌘ N",
            font(14.),
            color::shade(0x285846, 0xd2efe3),
        );
        if res.clicked() {
            self.prompt(Dialog::New, "");
        }
        body.add_space(11.);
        if row(&mut body, "search", "Search", "⌘ K", false).clicked() {
            self.prompt(Dialog::Search, "");
        }
        if row(&mut body, "calendar", "Daily note", "⌘ T", false).clicked() {
            self.daily(ui.ctx());
        }
        if row(&mut body, "graph", "Graph view", "⌘ G", self.graph).clicked() {
            self.toggle_graph();
        }
        body.add_space(13.);
        rule(&mut body, 6.);
        body.add_space(12.);
        ScrollArea::vertical()
            .id_salt("notes")
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
                let mut navigate = None;
                let mut reveal = None;
                if self
                    .prefs
                    .favorites
                    .iter()
                    .any(|p| self.idx.notes.contains_key(p))
                {
                    section(ui, "FAVORITES");
                    for key in &self.prefs.favorites {
                        if !self.idx.notes.contains_key(key) {
                            continue;
                        }
                        let res = row(ui, "file", title(key), "", false);
                        if res.clicked() {
                            navigate = Some(key.clone());
                        }
                        Popup::context_menu(&res)
                            .id(ui.id().with(("favorite menu", key)))
                            .frame(popup())
                            .show(|ui| {
                                ui.set_width(160.);
                                if row(ui, "folder", "Show in Finder", "", false).clicked() {
                                    reveal = Some(key.clone());
                                    ui.close();
                                }
                            });
                    }
                    ui.add_space(14.);
                }
                let heading = section(ui, "QUERIES");
                if tool(
                    ui,
                    heading.right_center() - vec2(14., 0.),
                    "plus",
                    "New query",
                    color::muted(),
                )
                .clicked()
                {
                    self.prompt(Dialog::Query, "");
                }
                let mut pick = None;
                let mut query_action = None;
                for path in &self.idx.queries {
                    let response = row(
                        ui,
                        "table",
                        title(path),
                        "",
                        self.active_query.as_ref().is_some_and(|q| q.path == *path),
                    )
                    .on_hover_text(path);
                    if response.clicked() {
                        pick = Some(path.clone());
                    }
                    response.context_menu(|ui| {
                        ui.set_width(160.);
                        for (icon, label, action) in [
                            ("edit", "Rename…", Dialog::Rename),
                            ("trash", "Delete…", Dialog::Delete),
                        ] {
                            if row(ui, icon, label, "", false).clicked() {
                                query_action = Some((action, path.clone()));
                                ui.close();
                            }
                        }
                    });
                }
                if let Some((action, path)) = query_action {
                    self.prompt(action, &path);
                }
                if let Some(path) = pick {
                    self.open_query(&path);
                }
                let head = section(ui, "FILES");
                if tool(
                    ui,
                    head.right_center() - vec2(17., 0.),
                    "newfolder",
                    "New folder",
                    color::muted(),
                )
                .clicked()
                {
                    self.prompt(Dialog::Folder, "");
                }
                if tool(
                    ui,
                    head.right_center() - vec2(47., 0.),
                    "refresh",
                    "Refresh files  ⌘ R",
                    color::muted(),
                )
                .clicked()
                    && self.save()
                {
                    self.refresh(ui.ctx());
                }
                let mut toggle = None;
                let mut new_in = None;
                let mut action = None;
                for (path, is_dir) in &self.tree {
                    let r = slot(ui, 33.);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let name = if *is_dir {
                        path.rsplit('/').next().unwrap()
                    } else {
                        title(path)
                    };
                    let indent = path.matches('/').count() as f32 * 17.;
                    let pos = r.left_center() + vec2(indent, 0.);
                    let selected =
                        !self.graph && self.active_query.is_none() && self.prefs.current == *path;
                    let res = click(ui, r, path);
                    let p = ui.painter();
                    if selected || res.hovered() {
                        p.rect_filled(
                            r.shrink2(vec2(0., 1.)),
                            6.,
                            if selected {
                                color::active()
                            } else {
                                color::hover()
                            },
                        );
                    }
                    let color = if selected {
                        color::mint()
                    } else if res.hovered() {
                        color::text()
                    } else {
                        color::body()
                    };
                    if *is_dir {
                        icon(
                            p,
                            pos + vec2(12., 0.),
                            13.,
                            color::muted(),
                            if self.prefs.collapsed.contains(path) {
                                "right"
                            } else {
                                "down"
                            },
                        );
                        icon(p, pos + vec2(32., -1.), 17., color::muted(), "folder");
                    } else {
                        icon(
                            p,
                            pos + vec2(18., 0.),
                            16.,
                            if selected {
                                color::mint()
                            } else {
                                color::dim()
                            },
                            "file",
                        );
                    }
                    let off = if *is_dir { 49. } else { 36. };
                    let add = *is_dir && ui.rect_contains_pointer(r);
                    let label = r.with_max_x(r.right() - if add { 32. } else { 2. });
                    let galley = text(
                        &p.with_clip_rect(label),
                        pos + vec2(off, 0.),
                        name,
                        font(15.7),
                        color,
                    );
                    if add
                        && tool(
                            ui,
                            r.right_center() - vec2(16., 0.),
                            "plus",
                            "New note here",
                            color::muted(),
                        )
                        .clicked()
                    {
                        new_in = Some(format!("{path}/"));
                    }
                    if res.clicked() {
                        if *is_dir {
                            toggle = Some(path.clone());
                        } else {
                            navigate = Some(path.clone());
                        }
                    }
                    Popup::context_menu(&res)
                        .id(ui.id().with(("file menu", path)))
                        .frame(popup())
                        .show(|ui| {
                            ui.set_width(160.);
                            if *is_dir
                                && row(ui, "newfolder", "New subfolder…", "", false).clicked()
                            {
                                action = Some((Dialog::Folder, format!("{path}/")));
                                ui.close();
                            }
                            if row(ui, "folder", "Show in Finder", "", false).clicked() {
                                reveal = Some(path.clone());
                                ui.close();
                            }
                            for (icon, label, kind) in [
                                ("edit", "Rename…", Dialog::Rename),
                                ("trash", "Delete…", Dialog::Delete),
                            ] {
                                if row(ui, icon, label, "", false).clicked() {
                                    action = Some((kind, path.clone()));
                                    ui.close();
                                }
                            }
                        });
                    if galley.right() > r.right() {
                        res.on_hover_text(name);
                    }
                }
                if reveal.is_some() {
                    self.reveal(reveal);
                }
                if let Some((kind, path)) = action {
                    self.prompt(kind, &path);
                }
                if let Some(dir) = toggle {
                    if !self.prefs.collapsed.remove(&dir) {
                        self.prefs.collapsed.insert(dir);
                    }
                    self.rebuild();
                }
                if let Some(name) = navigate {
                    self.open(&name, true);
                }
                if let Some(prefix) = new_in {
                    self.prompt(Dialog::New, &prefix);
                }
            });
        let footer = r.with_min_y(r.bottom() - 54.);
        line(
            ui.painter(),
            footer.left_top(),
            footer.right_top(),
            color::line(),
        );
        let switch = footer.with_max_x(footer.right() - 48.).shrink(7.);
        let res = click(ui, switch, "Open a vault folder");
        if res.hovered() {
            ui.painter().rect_filled(switch, 6., color::hover());
        }
        icon(
            ui.painter(),
            switch.left_center() + vec2(20., 0.),
            20.,
            color::muted(),
            "vault",
        );
        let label = self
            .prefs
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let name = if self.prefs.root == default_root() {
            "Personal vault"
        } else {
            &label
        };
        text(
            &ui.painter()
                .with_clip_rect(switch.with_max_x(switch.right() - 27.)),
            switch.left_center() + vec2(38., 0.),
            name,
            font(15.5),
            color::body(),
        );
        icon(
            ui.painter(),
            switch.right_center() - vec2(13., 0.),
            13.,
            color::muted(),
            "down",
        );
        Popup::from_toggle_button_response(&res)
            .frame(popup())
            .show(|ui| {
                ui.set_width(222.);
                if row(ui, "settings", "Settings…", "⌘ ,", false).clicked() {
                    self.ai = Some(ai::Panel::settings());
                }
                if row(ui, "folder", "Open folder…", "⌘ O", false).clicked() {
                    self.pick(ui.ctx());
                }
                if row(ui, "refresh", "Refresh vault", "⌘ R", false).clicked() && self.save() {
                    self.refresh(ui.ctx());
                }
                if row(ui, "vault", "Show in Finder", "", false).clicked() {
                    self.reveal(None);
                }
            });
        if tool(
            ui,
            footer.right_center() - vec2(27., 0.),
            "help",
            "Keyboard shortcuts",
            color::muted(),
        )
        .clicked()
        {
            self.prompt(Dialog::Help, "");
        }
    }

    fn reveal(&mut self, path: Option<String>) {
        let mut cmd = std::process::Command::new("open");
        if let Some(path) = path {
            cmd.arg("-R").arg(self.prefs.root.join(path));
        } else {
            cmd.arg(&self.prefs.root);
        }
        if let Err(e) = cmd.spawn() {
            self.error = e.to_string();
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, left_shown: f32) {
        let r = ui.max_rect();
        drag(ui, r);
        let mut l = r.left_center() + vec2(26., 0.);
        let hidden = 1. - left_shown;
        if hidden > 0. {
            // Clears the window buttons as the sidebar leaves.
            l.x += 77. * hidden;
            if tool(
                ui,
                l,
                "side",
                "Show sidebar",
                color::muted().gamma_multiply(hidden),
            )
            .clicked()
            {
                self.prefs.hide_left = false;
            }
            l.x += 37. * hidden;
        }
        let right = r.right_center() - vec2(26., 0.);
        if tool(
            ui,
            l,
            "back",
            "Back  ⌘ [",
            if self.back.is_empty() && !self.graph && self.active_query.is_none() {
                color::dim()
            } else {
                color::body()
            },
        )
        .clicked()
        {
            self.history(false);
        }
        if tool(
            ui,
            l + vec2(33., 0.),
            "next",
            "Forward  ⌘ ]",
            if self.forward.is_empty() {
                color::dim()
            } else {
                color::body()
            },
        )
        .clicked()
        {
            self.history(true);
        }
        l.x += 62.;
        line(
            ui.painter(),
            l - vec2(0., 9.),
            l + vec2(0., 9.),
            color::line(),
        );
        l.x += 19.;
        let p = ui.painter().with_clip_rect(r.with_max_x(right.x - 143.));
        if let Some(query) = &self.active_query {
            icon(&p, l + vec2(7., 0.), 18., color::mint(), "table");
            text(
                &p,
                l + vec2(26., 0.),
                title(&query.path),
                font(16.),
                color::body(),
            );
            if tool(ui, right, "close", "Close query", color::body()).clicked() {
                self.active_query = None;
            }
            return;
        }
        if self.graph {
            icon(&p, l + vec2(7., 0.), 18., color::mint(), "graph");
            text(
                &p,
                l + vec2(26., 0.),
                "Graph view",
                font(16.),
                color::body(),
            );
            if tool(ui, right, "close", "Close graph", color::body()).clicked() {
                self.toggle_graph();
            }
            return;
        }
        self.tab_strip(ui, r.with_min_x(l.x - 7.).with_max_x(right.x - 144.));
        if self.prefs.current.is_empty() {
            return;
        }
        let fav = self.prefs.favorites.contains(&self.prefs.current);
        if tool(
            ui,
            right - vec2(118., 0.),
            if fav { "fav" } else { "star" },
            "Toggle favorite  ⌘ D",
            if fav { color::gold() } else { color::muted() },
        )
        .clicked()
        {
            self.favorite();
        }
        if tool(
            ui,
            right - vec2(81., 0.),
            "code",
            "Toggle Markdown source  ⌘ /",
            if self.editor.source.is_some() {
                color::mint()
            } else {
                color::muted()
            },
        )
        .clicked()
        {
            self.editor.toggle_source();
        }
        let menu = tool(
            ui,
            right - vec2(44., 0.),
            "more",
            "Note actions",
            color::body(),
        );
        Popup::from_toggle_button_response(&menu)
            .frame(popup())
            .show(|ui| {
                ui.set_width(223.);
                if row(ui, "edit", "Rename or move", "", false).clicked() {
                    self.prompt(Dialog::Rename, "");
                }
                if row(ui, "copy", "Save a copy", "", false).clicked() {
                    self.prompt(Dialog::Copy, "");
                }
                if row(ui, "link", "Copy note link", "", false).clicked() {
                    ui.ctx()
                        .copy_text(format!("[[{}]]", self.idx.link_name(&self.prefs.current)));
                }
                if row(ui, "folder", "Show in Finder", "", false).clicked() {
                    self.reveal(Some(self.prefs.current.clone()));
                }
                if self.editor.source.is_none() {
                    rule(ui, 6.);
                    if row(ui, "right", "Collapse all", "", false).clicked() {
                        self.editor.fold_all(true);
                    }
                    if row(ui, "down", "Expand all", "", false).clicked() {
                        self.editor.fold_all(false);
                    }
                }
                rule(ui, 6.);
                if row(ui, "settings", "Settings…", "⌘ ,", false).clicked() {
                    self.ai = Some(ai::Panel::settings());
                }
                if row(ui, "trash", "Move to trash", "", false).clicked() {
                    self.prompt(Dialog::Delete, "");
                }
            });
        if tool(
            ui,
            right,
            "panels",
            "Toggle note details",
            if self.prefs.hide_right {
                color::dim()
            } else {
                color::body()
            },
        )
        .clicked()
        {
            self.prefs.hide_right = !self.prefs.hide_right;
            if !self.prefs.hide_right && r.width() < 750. {
                self.prefs.hide_left = true;
            }
        }
    }

    fn status(&self, ui: &mut Ui) {
        let r = ui.max_rect();
        line(ui.painter(), r.left_top(), r.right_top(), color::line());
        let l = r.left_center() + vec2(20., 0.);
        let state = if self.failed {
            "Unsaved"
        } else if self.dirty.is_some() {
            "Saving…"
        } else {
            "Saved"
        };
        icon(
            ui.painter(),
            l + vec2(6., 0.),
            15.,
            if self.failed {
                color::red()
            } else {
                color::mint()
            },
            if self.dirty.is_some() {
                "more"
            } else {
                "check"
            },
        );
        text(
            ui.painter(),
            l + vec2(20., 0.),
            state,
            font(13.5),
            color::muted(),
        );
        let words = if self.words == 1 {
            "1 word".to_owned()
        } else {
            format!("{} words", self.words)
        };
        let info = if self.graph {
            format!(
                "{} notes     •     Scroll to zoom, drag to pan",
                self.idx.notes.len()
            )
        } else if self.editor.source.is_some() {
            format!("{words}      ·      Markdown source")
        } else {
            let count = self.editor.doc.blocks.len();
            let unit = if count == 1 { "block" } else { "blocks" };
            format!("{count} {unit}      ·      {words}      ·      Markdown")
        };
        ui.painter().text(
            r.right_center() - vec2(20., 0.),
            Align2::RIGHT_CENTER,
            info,
            font(13.5),
            color::muted(),
        );
    }

    fn inspector(&mut self, ui: &mut Ui) {
        let r = ui.max_rect().shrink2(vec2(19., 0.));
        let header = |ui: &mut Ui, s: &str, symbol: &str| {
            let r = slot(ui, 32.);
            icon(
                ui.painter(),
                r.left_center() + vec2(9., 0.),
                17.,
                color::muted(),
                symbol,
            );
            text(
                ui.painter(),
                r.left_center() + vec2(28., 0.),
                s,
                bold(16.5),
                color::text(),
            );
            r
        };
        let mut area = child(ui, "details", r);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut area, |ui| {
                ui.add_space(17.);
                let head = header(ui, "Local graph", "graph");
                let expand = tool(
                    ui,
                    head.right_center() - vec2(10., 0.),
                    "expand",
                    "Open graph",
                    color::muted(),
                )
                .clicked();
                ui.add_space(10.);
                let graph = slot(ui, 154.);
                let link = self.graph_view.draw(ui, graph, false);
                if expand || link.as_deref() == Some("") {
                    self.toggle_graph();
                    return;
                }
                if let Some(path) = link {
                    self.open(&path, true);
                }
                ui.add_space(21.);
                rule(ui, 0.);
                ui.add_space(14.);
                header(ui, "Outline", "outline");
                ui.add_space(7.);
                let mut any = false;
                let current = self
                    .editor
                    .doc
                    .blocks
                    .iter()
                    .take(self.editor.caret.0 + 1)
                    .rposition(|b| matches!(b.kind(), Kind::Heading(_)));
                let mut selected = None;
                for (i, b) in self.editor.doc.blocks.iter().enumerate() {
                    if let Kind::Heading(depth) = b.kind() {
                        let r = slot(ui, 32.);
                        let label = inline::Inline::layout(b.kind(), b.label(), f32::INFINITY)
                            .job
                            .text;
                        let res = click(ui, r, &label);
                        let active = current.map_or(!any, |at| at == i);
                        if res.hovered() {
                            ui.painter().rect_filled(r, 6., color::hover());
                        }
                        let x = r.left() + 4.;
                        ui.painter().line_segment(
                            [pos2(x, r.top()), pos2(x, r.bottom())],
                            (2., if active { color::mint() } else { color::line() }),
                        );
                        text(
                            &ui.painter_at(r),
                            r.left_center() + vec2(18. + depth.saturating_sub(2) as f32 * 10., 0.),
                            &label,
                            font(15.),
                            if active { color::mint() } else { color::body() },
                        );
                        if res.clicked() {
                            selected = Some(i);
                        }
                        any = true;
                    }
                }
                if let Some(i) = selected {
                    self.editor.jump_to(i);
                }
                if !any {
                    let r = slot(ui, 29.);
                    text(
                        ui.painter(),
                        r.left_center(),
                        "No headings yet",
                        font(15.),
                        color::muted(),
                    );
                }
                ui.add_space(20.);
                rule(ui, 0.);
                ui.add_space(14.);
                let head = header(ui, "Backlinks", "link");
                let count = head.right_center() - vec2(12., 0.);
                ui.painter().rect_filled(
                    Rect::from_center_size(count, vec2(24., 20.)),
                    5.,
                    color::hover(),
                );
                ui.painter().text(
                    count,
                    Align2::CENTER_CENTER,
                    self.backlinks.len().to_string(),
                    font(14.),
                    color::body(),
                );
                ui.add_space(9.);
                if self.backlinks.is_empty() {
                    let r = slot(ui, 28.);
                    text(
                        ui.painter(),
                        r.left_center(),
                        "No incoming links",
                        font(15.),
                        color::muted(),
                    );
                }
                let mut target = None;
                for (path, excerpt) in &self.backlinks {
                    let block = document::Block::parse(excerpt);
                    let mut inline = inline::Inline::layout(
                        Kind::Text,
                        block.label(),
                        ui.available_width() - 2.,
                    );
                    inline.job.wrap.max_rows = 2;
                    for s in &mut inline.job.sections {
                        s.format.font_id = font(14.5);
                        s.format.line_height = Some(20.);
                        s.format.underline = Stroke::NONE;
                        if s.format.color != color::mint() {
                            s.format.color = color::muted()
                        }
                    }
                    let g = ui.fonts_mut(|f| f.layout_job(inline.job));
                    let r = slot(ui, g.size().y + 40.);
                    let res = click(ui, r, path);
                    if res.hovered() {
                        ui.painter().rect_filled(r, 6., color::hover());
                    }
                    icon(
                        ui.painter(),
                        r.min + vec2(9., 12.),
                        15.,
                        color::muted(),
                        "file",
                    );
                    text(
                        &ui.painter_at(r),
                        r.min + vec2(24., 12.),
                        title(path),
                        bold(15.),
                        color::body(),
                    );
                    ui.painter()
                        .galley(r.min + vec2(0., 27.), g, color::muted());
                    if res.clicked() {
                        target = Some(path.clone());
                    }
                    ui.add_space(5.);
                }
                if let Some(name) = target {
                    self.open(&name, true);
                }
            });
    }
    fn modal(&mut self, ctx: &Context, d: Dialog) {
        use Dialog::*;
        let (heading, ok, detail) = match d {
            Search => ("Search vault", "Create note", ""),
            Query => (
                "New query",
                "Create",
                "Save a table view of the notes in your vault.",
            ),
            New => (
                "New note",
                "Create",
                "Use a slash to place your note in a folder.",
            ),
            Folder => (
                "New folder",
                "Create",
                "Separate nested folders with a slash.",
            ),
            Rename if self.idx.queries.contains(&self.target) => (
                "Rename query",
                "Rename",
                "The notes in this query will stay in place.",
            ),
            Delete if self.idx.queries.contains(&self.target) => (
                "Move query to trash?",
                "Move to trash",
                "Only the saved query will be removed. Your notes will stay in place.",
            ),
            Rename if self.target_dir => (
                "Rename folder",
                "Rename",
                "Existing links in other files will keep their original paths.",
            ),
            Rename => (
                "Rename or move",
                "Rename",
                "Existing links in other files will keep their original names.",
            ),
            Copy => (
                "Save a copy",
                "Save copy",
                "Your original file will stay in place.",
            ),
            Delete if self.target_dir => (
                "Move folder to trash?",
                "Move to trash",
                "The folder and all its contents will move to the vault’s .trash folder.",
            ),
            Delete => (
                "Move note to trash?",
                "Move to trash",
                "You can recover the file from the vault’s .trash folder.",
            ),
            Reload => (
                "Discard local edits?",
                "Reload",
                "Reload the version on disk. Your unsaved edits will be lost.",
            ),
            Help => ("Keyboard shortcuts", "Done", ""),
        };
        let location = format!("In {}", self.target.replace('/', " / "));
        let detail = if matches!(d, New | Folder) && !self.target.is_empty() {
            &location
        } else {
            detail
        };
        let mut accept = false;
        let mut cancel = false;
        let result = Modal::new("dialog".into())
            .frame(popup().inner_margin(20))
            .show(ctx, |ui| {
                ui.set_width(if d == Search { 525. } else { 427. });
                let h = slot(ui, 31.);
                text(
                    ui.painter(),
                    h.left_center(),
                    heading,
                    bold(22.),
                    color::text(),
                );
                cancel = tool(
                    ui,
                    h.right_center() - vec2(12., 0.),
                    "close",
                    "Close",
                    color::muted(),
                )
                .clicked();
                ui.add_space(16.);
                if d == Help {
                    ScrollArea::vertical()
                        .max_height(ctx.content_rect().height() - 172.)
                        .show(ui, |ui| {
                            for (title, key) in [
                                ("New note", "⌘ N"),
                                ("Search vault", "⌘ K"),
                                ("Close tab", "⌘ W"),
                                ("Next / previous tab", "⌃ Tab  /  ⇧ ⌃ Tab"),
                                ("Select tab", "⌘ 1–9"),
                                ("Collapse / expand", "⌘ ⌥ F"),
                                ("Daily note", "⌘ T"),
                                ("Graph view", "⌘ G"),
                                ("Favorite note", "⌘ D"),
                                ("Open a folder", "⌘ O"),
                                ("Markdown source", "⌘ /"),
                                ("Undo / redo", "⌘ Z  /  ⇧ ⌘ Z"),
                                ("Zoom in / out", "⌥ ⌘ →  /  ←"),
                                ("Move a block", "⇧ ⌘ ↑  /  ↓"),
                                ("Settings", "⌘ ,"),
                                ("Block menu", "/"),
                                ("Insert table", "/table"),
                                ("Table · across / down", "Tab  /  Enter"),
                                ("Exit table or code block", "⌘ Enter"),
                                ("Link a note", "[["),
                                ("Bold / italic", "⌘ B  /  ⌘ I"),
                            ] {
                                let r = slot(ui, 26.);
                                text(
                                    ui.painter(),
                                    r.left_center(),
                                    title,
                                    font(16.),
                                    color::body(),
                                );
                                ui.painter().text(
                                    r.right_center(),
                                    Align2::RIGHT_CENTER,
                                    key,
                                    bold(15.),
                                    color::mint(),
                                );
                            }
                        });
                } else if matches!(d, Delete | Reload) {
                    ui.label(RichText::new(&self.target).size(18.).color(color::text()));
                } else {
                    let id = ui.id().with("query");
                    let previous = self.choice;
                    if d == Search && !self.results.is_empty() {
                        let n = self.results.len();
                        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                            self.choice = (self.choice + 1) % n;
                        }
                        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                            self.choice = (self.choice + n - 1) % n;
                        }
                    }
                    let field = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id(id)
                            .font(font(18.))
                            .text_color(color::text())
                            .hint_text(if d == Search {
                                "Search titles, text or #tags"
                            } else if d == Query
                                || (d == Rename && self.idx.queries.contains(&self.target))
                            {
                                "Query name"
                            } else if d == Folder || (d == Rename && self.target_dir) {
                                "Folder name"
                            } else {
                                "Note name"
                            })
                            .margin(12)
                            .desired_width(f32::INFINITY),
                    );
                    if self.first {
                        field.request_focus();
                        let mut state = text_edit::TextEditState::default();
                        let len = self.query.chars().count();
                        let start = if d == Rename {
                            self.query
                                .rsplit_once('/')
                                .map_or(0, |(dir, _)| dir.chars().count() + 1)
                        } else {
                            0
                        };
                        state.cursor.set_char_range(Some(text::CCursorRange::two(
                            text::CCursor::new(start),
                            text::CCursor::new(len),
                        )));
                        state.store(ctx, id);
                    }
                    if field.changed() {
                        self.choice = 0;
                        if d == Search {
                            self.results = self.idx.search(&self.query);
                        }
                    }
                    if d == Search {
                        ui.add_space(10.);
                        if self.results.is_empty() {
                            ui.label("No matches. Press Enter to create a note.");
                        }
                        let n = self.results.len();
                        if n > 0 {
                            self.choice = self.choice.min(n - 1);
                            let mut scroll = ScrollArea::vertical()
                                .max_height(322_f32.min(ctx.content_rect().height() - 214.));
                            if field.changed() || self.first || previous != self.choice {
                                scroll = scroll.vertical_scroll_offset(
                                    self.choice.saturating_sub(3) as f32 * 46.,
                                );
                            }
                            scroll.show_rows(ui, 46., n, |ui, range| {
                                for j in range {
                                    let hit = &self.results[j];
                                    let key = &hit.path;
                                    let r = slot(ui, 46.);
                                    let res = click(ui, r, key);
                                    if res.hovered() || self.choice == j {
                                        ui.painter().rect_filled(
                                            r,
                                            6.,
                                            if self.choice == j {
                                                color::active()
                                            } else {
                                                color::hover()
                                            },
                                        );
                                    }
                                    let c = if j == self.choice {
                                        color::mint()
                                    } else {
                                        color::text()
                                    };
                                    icon(
                                        ui.painter(),
                                        r.left_center() + vec2(18., 0.),
                                        17.,
                                        c,
                                        "file",
                                    );
                                    text(
                                        &ui.painter_at(r),
                                        r.min + vec2(36., 14.),
                                        title(key),
                                        bold(16.),
                                        c,
                                    );
                                    text(
                                        &ui.painter_at(r),
                                        r.min + vec2(36., 33.),
                                        &hit.preview(&self.idx.notes[key]),
                                        font(14.),
                                        color::muted(),
                                    );
                                    if res.clicked() {
                                        self.choice = j;
                                        accept = true
                                    }
                                }
                            });
                        }
                    }
                }
                if !detail.is_empty() {
                    ui.add_space(12.);
                    ui.label(RichText::new(detail).color(color::muted()).size(15.));
                }
                if !self.error.is_empty() {
                    ui.add_space(10.);
                    ui.colored_label(color::red(), &self.error);
                }
                ui.add_space(16.);
                if d == Search && !self.results.is_empty() {
                    let r = slot(ui, 20.);
                    text(
                        ui.painter(),
                        r.left_center(),
                        &format!("{} notes", self.results.len()),
                        font(14.),
                        color::muted(),
                    );
                    ui.painter().text(
                        r.right_center(),
                        Align2::RIGHT_CENTER,
                        "↑ ↓ Navigate       Enter Open       Esc Close",
                        font(14.),
                        color::muted(),
                    );
                } else {
                    let r = slot(ui, 35.);
                    accept |= button(
                        ui,
                        r.with_min_x(r.right() - 137.),
                        ok,
                        if matches!(d, Delete | Reload) {
                            color::red()
                        } else {
                            color::mint()
                        },
                    );
                    if d != Help {
                        cancel |= button(
                            ui,
                            r.with_min_x(r.right() - 237.).with_max_x(r.right() - 147.),
                            "Cancel",
                            color::hover(),
                        );
                    }
                }
            });
        if !self.first && ctx.input(|i| i.key_pressed(Key::Enter)) {
            accept = true;
        }
        self.first = false;
        if cancel || result.should_close() || (accept && self.submit(ctx)) {
            self.dialog = None;
            if !self.failed {
                self.error.clear();
            }
            ctx.request_repaint();
        }
    }
}
