use crate::{
    style::*,
    vault::{Index, title},
};
use eframe::egui::*;
use std::collections::HashMap;

#[derive(Default)]
pub struct Graph {
    nodes: Vec<(String, Vec2)>,
    edges: Vec<(usize, usize)>,
    scale: f32,
    pan: Vec2,
}
impl Graph {
    pub fn rebuild(
        &mut self,
        idx: &Index,
        current: &str,
        full: bool,
        backlinks: &[(String, String)],
    ) {
        self.nodes.clear();
        self.edges.clear();
        self.scale = 1.;
        self.pan = Vec2::ZERO;
        // The global graph is still available after closing the last note tab.
        let current = if full && current.is_empty() {
            idx.notes.keys().next().map_or("", String::as_str)
        } else {
            current
        };
        let Some(entry) = idx.notes.get(current) else {
            return;
        };
        let mut paths = vec![current];
        if full {
            paths.extend(
                idx.notes
                    .keys()
                    .filter(|s| *s != current)
                    .map(String::as_str),
            );
        } else {
            for target in entry
                .links
                .iter()
                .filter_map(|(link, _)| idx.resolve(current, link))
                .chain(backlinks.iter().map(|(p, _)| p.as_str()))
            {
                if !paths.contains(&target) {
                    paths.push(target)
                }
                if paths.len() == 11 {
                    break;
                }
            }
        }
        let ids: HashMap<_, _> = paths.iter().enumerate().map(|(i, &s)| (s, i)).collect();
        let count = paths.len();
        for (i, &path) in paths.iter().enumerate() {
            let angle = if count <= 11 {
                i.saturating_sub(1) as f32 * std::f32::consts::TAU / (count - 1).max(1) as f32
                    - 2.65
            } else {
                i as f32 * 2.399963
            };
            let radius = if i == 0 {
                0.
            } else if count <= 11 {
                if i % 2 == 1 { 0.98 } else { 0.85 }
            } else {
                (i as f32 / count as f32).sqrt()
            };
            self.nodes
                .push((path.to_owned(), Vec2::angled(angle) * radius));
            for (link, _) in &idx.notes[path].links {
                if let Some(other) = idx.resolve(path, link)
                    && let Some(&j) = ids.get(other)
                    && i != j
                {
                    self.edges.push((i, j))
                }
            }
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, r: Rect, full: bool) -> Option<String> {
        let response = ui.interact(r, ui.id().with("network"), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, 10., if full { color::bg() } else { color::side() });
        let spacing = if full { 24. } else { 15. };
        for x in 0..(r.width() / spacing) as i32 {
            for y in 0..(r.height() / spacing) as i32 {
                p.circle_filled(
                    r.min + vec2(8. + x as f32 * spacing, 8. + y as f32 * spacing),
                    0.75,
                    color::shade(0x30363c, 0xd8dde3),
                );
            }
        }
        if full {
            if response.double_clicked() {
                self.pan = Vec2::ZERO;
                self.scale = 1.;
            }
            if response.dragged() {
                self.pan += response.drag_delta();
            }
            if response.hovered() {
                self.scale = (self.scale
                    * ui.input(|s| s.zoom_delta() * (s.smooth_scroll_delta.y * 0.004).exp()))
                .clamp(0.35, 25.);
            }
        }
        let size = if full {
            r.size() * 0.39
        } else {
            r.size() * 0.405
        };
        let pos = |i: usize| r.center() + self.nodes[i].1 * size * self.scale + self.pan;
        let hover = response
            .hover_pos()
            .and_then(|pt| (0..self.nodes.len()).find(|&i| pos(i).distance(pt) < 14.));
        for &(i, j) in &self.edges {
            let lit = hover == Some(i) || hover == Some(j);
            p.line_segment(
                [pos(i), pos(j)],
                Stroke::new(
                    1.2_f32,
                    if lit {
                        color::mint()
                    } else {
                        color::shade(0x45535e, 0xb3bdc7)
                    },
                ),
            );
        }
        for (i, (path, _)) in self.nodes.iter().enumerate().rev() {
            let point = pos(i);
            if !r.contains(point) {
                continue;
            }
            let c = [
                color::mint(),
                color::blue(),
                color::lilac(),
                color::gold(),
                color::shade(0x79cbcf, 0x1b7f86),
                color::shade(0xf19eb1, 0xb83e5e),
            ][i % 6];
            let radius = if full {
                if i == 0 { 11. } else { 8. }
            } else if i == 0 {
                8.
            } else {
                5.5
            };
            if i == 0 || hover == Some(i) {
                p.circle_filled(point, radius + 6., c.gamma_multiply(0.16));
                p.circle_stroke(point, radius + 5., (1., c.gamma_multiply(0.6)));
            }
            p.circle_filled(point, radius, c);
            if full && (self.nodes.len() < 60 || self.scale > 3. || i == 0) {
                p.text(
                    point + vec2(0., radius + 8.),
                    Align2::CENTER_TOP,
                    title(path),
                    font(15.),
                    color::body(),
                );
            }
            if hover == Some(i) {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if response.clicked() {
                    return Some(path.clone());
                }
            }
        }
        if let Some(i) = hover {
            response.on_hover_text(title(&self.nodes[i].0));
        } else if !full && response.clicked() {
            return Some(String::new());
        }
        None
    }
}
