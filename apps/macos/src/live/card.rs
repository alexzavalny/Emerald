use super::*;

pub enum Command {
    Change(Provider),
    Delete,
    Settings,
}

pub(super) fn paragraph(p: &Painter, r: Rect, s: &str, f: FontId, c: Color32, lines: usize) {
    let mut job = text::LayoutJob::simple(s.into(), f, c, r.width().max(1.));
    job.wrap.max_rows = lines;
    job.wrap.break_anywhere = lines == 1;
    let galley = p.layout_job(job);
    p.galley(r.left_top(), galley, c);
}

impl Live {
    pub fn card(&mut self, ui: &mut Ui, source: &str) -> Option<Command> {
        let reference = LiveBlockRef::parse(source)?;
        let height = match reference.provider {
            Provider::ChessResults => super::standing::height(self.entries.get(&reference.key())),
            _ => 190.,
        };
        let r = slot(ui, height);
        if !ui.is_rect_visible(r) {
            return None;
        }
        let configured = self.ready(reference.provider);
        let entry = self.request(ui.ctx(), reference);
        let (url, label, credit) = match reference.provider {
            Provider::Imdb => (
                format!("https://www.imdb.com/title/{}/", reference.id),
                "IMDb ↗",
                "via OMDb",
            ),
            Provider::Fide => (
                format!("https://ratings.fide.com/profile/{}", reference.id),
                "FIDE ↗",
                "via Lichess",
            ),
            Provider::ChessResults => {
                let (tournament, player) = reference.id.split_once('/')?;
                (
                    format!(
                        "https://chess-results.com/tnr{tournament}.aspx?lan=1&art=9&snr={player}"
                    ),
                    "Chess-Results ↗",
                    "",
                )
            }
        };
        let res = ui.interact(r, ui.id().with("live"), Sense::click());
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, reference.label));
        if res.clicked() {
            res.request_focus()
        }
        let mut command = None;
        if res.has_focus()
            && ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Backspace)
                    || i.consume_key(Modifiers::NONE, Key::Delete)
            })
        {
            command = Some(Command::Delete)
        }
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        p.rect_filled(r, 12., color::surface());
        p.rect_stroke(
            r,
            12.,
            Stroke::new(
                1_f32,
                if res.has_focus() {
                    color::mint()
                } else {
                    color::border()
                },
            ),
            StrokeKind::Inside,
        );
        let inner = r.shrink(14.);
        let body = match reference.provider {
            Provider::Fide => super::player::draw(ui, &p, inner, reference, entry),
            Provider::Imdb => movie(ui, &p, inner, reference, entry),
            Provider::ChessResults => super::standing::draw(&p, inner, reference, entry),
        };
        let at = |y: f32| body.with_min_y(body.top() + y);
        let foot = body.height() - 19.;
        let width = if reference.provider == Provider::ChessResults {
            112.
        } else {
            59.
        };
        let link = at(foot).with_max_x(body.left() + width);
        text(&p, link.left_center(), label, bold(13.), color::mint());
        if click(ui, link, label).clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(&url))
        }
        let info = at(foot).with_min_x(link.right() + 4.);
        if !configured {
            text(
                &p,
                info.left_center(),
                "Settings…",
                font(13.),
                color::mint(),
            );
            if click(ui, info, "Configure OMDb").clicked() {
                command = Some(Command::Settings)
            }
        } else if entry.card.is_some() {
            let status = if entry.error.is_some() {
                "Cached · Refresh failed"
            } else {
                credit
            };
            paragraph(&p, info, status, font(12.), color::muted(), 1);
        }
        let mut reload = false;
        res.context_menu(|ui| {
            if ui.button("Reload").clicked() {
                reload = true;
                ui.close()
            }
            if ui.button("Change…").clicked() {
                command = Some(Command::Change(reference.provider));
                ui.close()
            }
            ui.separator();
            if ui.button("Copy link").clicked() {
                ui.ctx().copy_text(url);
                ui.close()
            }
            if ui.button("Copy Markdown").clicked() {
                ui.ctx().copy_text(source.into());
                ui.close()
            }
            ui.separator();
            if ui.button("Delete").clicked() {
                command = Some(Command::Delete);
                ui.close()
            }
        });
        if reload {
            self.reload(ui.ctx(), reference);
        }
        command
    }
}

fn movie(ui: &Ui, p: &Painter, inner: Rect, reference: LiveBlockRef, entry: &Entry) -> Rect {
    let mut body = inner;
    if inner.width() > 365. {
        let cover = inner.with_max_x(inner.left() + 108.);
        if let Some(texture) = &entry.artwork {
            Image::new(texture).corner_radius(7).paint_at(ui, cover);
        } else {
            p.rect_filled(cover, 7., color::hover());
            p.text(
                cover.center(),
                Align2::CENTER_CENTER,
                "IMDb",
                bold(19.),
                color::muted(),
            );
        }
        body.min.x += 124.;
    }
    let at = |y: f32| body.with_min_y(body.top() + y);
    let mut heading = body;
    let mut title = reference.label;
    if let Some(Card::Movie(m)) = &entry.card {
        title = &m.title;
        if !m.rating.is_empty() && body.width() > 155. {
            heading.max.x -= 65.;
            p.text(
                body.right_top() + vec2(0., 2.),
                Align2::RIGHT_TOP,
                format!("★ {}", m.rating),
                bold(16.),
                color::gold(),
            );
        }
        let facts = [&m.year, &m.runtime, &m.genre]
            .into_iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        paragraph(p, at(28.), &facts, font(13.), color::muted(), 1);
        paragraph(p, at(53.), &m.plot, font(14.), color::body(), 3);
        for (offset, label, field) in [(108., "Director", &m.director), (126., "Cast", &m.actors)] {
            if !field.is_empty() {
                paragraph(
                    p,
                    at(offset),
                    &format!("{label}   {field}"),
                    font(13.),
                    color::muted(),
                    1,
                );
            }
        }
    } else {
        paragraph(
            p,
            at(45.),
            entry.error.unwrap_or("Loading movie details…"),
            font(15.),
            color::muted(),
            3,
        );
    }
    paragraph(
        p,
        heading,
        if title.is_empty() {
            reference.id
        } else {
            title
        },
        bold(21.),
        color::text(),
        1,
    );
    body
}
