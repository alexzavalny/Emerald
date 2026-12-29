use super::*;
use document::Block;

pub struct Picker {
    pub provider: Provider,
    path: String,
    index: usize,
    original: Block,
    query: String,
    choice: usize,
    changed: Instant,
    focus: bool,
}

impl Picker {
    pub fn new(provider: Provider, path: &str, index: usize, original: &Block) -> Self {
        Self {
            provider,
            path: path.into(),
            index,
            original: original.clone(),
            query: String::new(),
            choice: 0,
            changed: Instant::now(),
            focus: true,
        }
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        live: &mut Live,
        path: &str,
        editor: &mut Editor,
    ) -> bool {
        if path != self.path || editor.doc.blocks.get(self.index) != Some(&self.original) {
            return true;
        }
        let (name, credit, website, hint) = match self.provider {
            Provider::Imdb => (
                "IMDb",
                "Data by OMDb",
                "https://www.omdbapi.com/",
                "Search by title, IMDb link or ID…",
            ),
            Provider::Fide => (
                "FIDE",
                "Ratings via Lichess",
                "https://lichess.org/fide",
                "Search by player name, FIDE link or ID…",
            ),
            Provider::ChessResults => (
                "Tournament result",
                "Chess-Results",
                "https://chess-results.com/",
                "Search by player name or paste a player’s link…",
            ),
        };
        let modal = Modal::new(Id::new(("live_search", name)))
            .frame(popup().corner_radius(14).inner_margin(16))
            .show(ctx, |ui| {
                ui.set_width(440.);
                ui.spacing_mut().item_spacing.y = 8.;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).font(bold(18.)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.hyperlink_to(
                            RichText::new(credit).size(12.).color(color::muted()),
                            website,
                        );
                    });
                });
                let accept = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                let field = input(ui, TextEdit::singleline(&mut self.query).hint_text(hint));
                if std::mem::take(&mut self.focus) {
                    field.request_focus()
                }
                if field.changed() {
                    self.changed = Instant::now();
                    self.choice = 0;
                    live.search_error = None;
                }
                let q = self.query.trim();
                if q.is_empty() {
                    return None;
                }
                let delay = Duration::from_millis(380).saturating_sub(self.changed.elapsed());
                if !delay.is_zero() && !accept {
                    ctx.request_repaint_after(delay);
                    return None;
                }
                let hits = match live.search(ctx, self.provider, q) {
                    Ok([]) => {
                        ui.label("No matches");
                        return None;
                    }
                    Ok(rows) => rows,
                    Err(message) => {
                        ui.label(message);
                        return None;
                    }
                };
                let n = hits.len();
                self.choice = self.choice.min(n - 1);
                let down = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
                let up = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
                if down {
                    self.choice = (self.choice + 1) % n
                }
                if up {
                    self.choice = (self.choice + n - 1) % n
                }
                let mut select = accept.then_some(self.choice);
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 185.).clamp(100., 360.))
                    .show(ui, |ui| {
                        for (i, hit) in hits.iter().enumerate() {
                            let r = slot(ui, 42.);
                            let res = click(ui, r, &hit.title);
                            if res.hovered() && ui.input(|k| k.pointer.is_moving()) {
                                self.choice = i
                            }
                            if self.choice == i {
                                ui.painter().rect_filled(r, 6., color::active());
                                if up || down {
                                    res.scroll_to_me(None)
                                }
                            }
                            let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                            super::card::paragraph(
                                &p,
                                r.shrink2(vec2(9., 2.)),
                                &hit.title,
                                bold(15.),
                                color::text(),
                                1,
                            );
                            text(
                                &p,
                                r.left_top() + vec2(9., 31.),
                                &hit.subtitle,
                                font(13.),
                                color::muted(),
                            );
                            if res.clicked() {
                                select = Some(i)
                            }
                        }
                    });
                select.map(|i| {
                    LiveBlockRef {
                        provider: self.provider,
                        id: &hits[i].id,
                        label: &hits[i].title,
                    }
                    .markdown()
                })
            });
        if let Some(markdown) = modal.inner {
            editor.insert_live(self.index, markdown);
            return true;
        }
        modal.should_close()
    }
}

impl Live {
    fn search(
        &mut self,
        ctx: &Context,
        provider: Provider,
        q: &str,
    ) -> emerald_live_blocks::Result<&[Hit]> {
        let key = format!("{}:{q}", provider.scheme());
        if let Some((when, hits)) = self.searches.get(&key)
            && when.elapsed().as_secs() < 3600
        {
            return Ok(hits);
        }
        if let Some((query, error)) = &self.search_error
            && query == &key
        {
            return Err(error);
        }
        if self.searching.is_none() {
            self.searching = Some(q.into());
            let query = q.to_owned();
            let service = self.service.clone();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let result = service.search(provider, &query);
                let _ = tx.send(Message::Results(key, result));
                ctx.request_repaint();
            });
        }
        Err("Searching…")
    }
}
