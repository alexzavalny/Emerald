use crate::style::*;
use eframe::egui::*;
use serde_yaml::Value;
use std::collections::BTreeMap;

#[derive(Default, Clone)]
pub struct Properties {
    raw: String,
    pub fields: BTreeMap<String, String>,
    pub locked: bool,
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.contains(['\n', '\r']) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null => Some(String::new()),
        Value::Sequence(v) if v.iter().all(|i| i.is_string()) => serde_json::to_string(v).ok(),
        _ => None,
    }
}

pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || " _-".contains(c))
        && matches!(serde_yaml::from_str::<Value>(key),Ok(Value::String(s)) if s==key)
}

impl Properties {
    pub fn split(text: &str) -> (Self, &str) {
        let Some(rest) = text
            .strip_prefix("---\n")
            .or_else(|| text.strip_prefix("---\r\n"))
        else {
            return (Self::default(), text);
        };
        let mut len = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                let contents = &rest[..len];
                if !contents.trim().is_empty()
                    && !contents
                        .lines()
                        .any(|l| l.contains(':') || l.trim_start().starts_with('#'))
                {
                    break;
                }
                let end = text.len() - rest.len() + len + line.len();
                let mut p = Self {
                    raw: text[..end].into(),
                    ..Default::default()
                };
                // Only patch unambiguous single-line fields. Never serialize the entire YAML document.
                for row in contents
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                {
                    let Some((key, _)) = row.split_once(':') else {
                        p.locked = true;
                        continue;
                    };
                    if !valid_key(key) || p.fields.contains_key(key) {
                        p.locked = true;
                        continue;
                    }
                    let value = serde_yaml::from_str::<Value>(row)
                        .ok()
                        .and_then(|v| scalar(v.get(key)?));
                    if let Some(value) = value {
                        p.fields.insert(key.into(), value);
                    } else {
                        p.locked = true;
                    }
                }
                if !contents.trim().is_empty()
                    && !matches!(
                        serde_yaml::from_str::<Value>(contents),
                        Ok(Value::Mapping(_) | Value::Null)
                    )
                {
                    p.locked = true;
                }
                return (p, &text[end..]);
            }
            len += line.len();
        }
        (Self::default(), text)
    }
    pub fn lines(&self) -> usize {
        self.raw.lines().count()
    }
    pub fn join(&self, body: &str, crlf: bool) -> String {
        let mut out = self.raw.clone();
        if !body.is_empty() && !out.is_empty() && !out.ends_with('\n') {
            out.push_str(if crlf { "\r\n" } else { "\n" });
        }
        out.push_str(body);
        out
    }
    pub fn set(&mut self, key: &str, value: Option<&str>, crlf: bool) {
        if self.locked || !valid_key(key) {
            return;
        }
        let nl = if crlf { "\r\n" } else { "\n" };
        let row = value.map(|s| {
            let encoded = if matches!(s, "true" | "false")
                || serde_json::from_str::<serde_json::Number>(s).is_ok()
                || serde_json::from_str::<Vec<String>>(s).is_ok()
            {
                s.to_string()
            } else {
                serde_json::to_string(s).unwrap()
            };
            format!("{key}: {encoded}{nl}")
        });
        let mut out = format!("---{nl}");
        let mut found = false;
        for line in self.raw.split_inclusive('\n').skip(1) {
            if line.trim_end() == "---" {
                break;
            }
            if line.split_once(':').is_some_and(|(k, _)| k == key) {
                found = true;
                if let Some(r) = &row {
                    out.push_str(r)
                }
            } else {
                out.push_str(line)
            }
        }
        if !found && let Some(r) = row {
            out.push_str(&r)
        }
        if out.len() == 3 + nl.len() {
            *self = Self::default();
            return;
        }
        out.push_str("---");
        out.push_str(nl);
        *self = Self::split(&out).0;
    }
    pub fn show(&mut self, ui: &mut Ui, crlf: bool, draft: &mut Option<Draft>) -> bool {
        if self.locked {
            ui.colored_label(MUTED, "Complex properties · edit in source view");
            return false;
        }
        if self.fields.is_empty() && draft.is_none() {
            return false;
        }
        let mut edit = None;
        let label_width = (ui.available_width() * 0.32).min(178.);
        for (key, value) in &self.fields {
            let r = slot(ui, 34.);
            let hover = ui.rect_contains_pointer(r);
            if hover {
                ui.painter().rect_filled(r, 6., SURFACE);
            }
            let split = r.left() + label_width;
            text(
                &ui.painter().with_clip_rect(r.with_max_x(split - 6.)),
                r.left_center() + vec2(10., 0.),
                key,
                font(14.),
                MUTED,
            );
            let mut val = value.clone();
            if input(
                ui,
                r.with_min_x(split).with_max_x(r.right() - 34.),
                ui.id().with(("property", key)),
                &mut val,
                "Empty",
            )
            .changed()
            {
                edit = Some((key.clone(), Some(val)));
            }
            if hover
                && tool(
                    ui,
                    r.right_center() - vec2(16., 0.),
                    "close",
                    "Remove property",
                    MUTED,
                )
                .clicked()
            {
                edit = Some((key.clone(), None));
            }
        }
        if let Some(d) = draft {
            if !self.fields.is_empty() {
                ui.add_space(4.);
            }
            let r = slot(ui, 42.);
            let split = r.left() + label_width.min((r.width() - 100.).max(0.) * 0.48);
            let id = ui.id().with("new-property");
            let name = input(ui, r.with_max_x(split), id, &mut d.name, "Property");
            if !d.started {
                name.request_focus();
                d.started = true;
            }
            let value = input(
                ui,
                r.with_min_x(split + 1.).with_max_x(r.right() - 98.),
                id.with("value"),
                &mut d.value,
                "Value",
            );
            let focused = name.has_focus() || value.has_focus();
            ui.painter().rect_stroke(
                r,
                9.,
                (1., if focused { rgb(0x407466) } else { LINE }),
                StrokeKind::Inside,
            );
            line(
                ui.painter(),
                pos2(split, r.top() + 10.),
                pos2(split, r.bottom() - 10.),
                LINE,
            );
            let key = d.name.trim();
            let issue = validation(key, |k| self.fields.contains_key(k));
            let enabled = !key.is_empty() && issue.is_none();
            let add = add_button(
                ui,
                r.with_min_x(r.right() - 95.)
                    .with_max_x(r.right() - 36.)
                    .shrink2(vec2(0., 6.)),
                enabled,
            );
            let cancel = tool(
                ui,
                r.right_center() - vec2(18., 0.),
                "close",
                "Cancel  Esc",
                MUTED,
            )
            .clicked();
            if let Some(msg) = issue {
                ui.add_space(5.);
                ui.label(RichText::new(msg).color(GOLD).size(13.));
            }
            if cancel || ui.input(|i| i.key_pressed(Key::Escape)) {
                *draft = None;
            } else if enabled
                && (add
                    || ((name.lost_focus() || value.lost_focus())
                        && ui.input(|i| i.key_pressed(Key::Enter))))
            {
                edit = Some((key.to_owned(), Some(d.value.clone())));
                *draft = None;
            }
        }
        ui.add_space(14.);
        if let Some((key, val)) = edit {
            self.set(&key, val.as_deref(), crlf);
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
pub struct Draft {
    name: String,
    value: String,
    started: bool,
}

fn input(ui: &mut Ui, r: Rect, id: Id, val: &mut String, hint: &str) -> Response {
    ui.place(
        r,
        TextEdit::singleline(val)
            .id(id)
            .frame(false)
            .min_size(r.size())
            .vertical_align(Align::Center)
            .margin(Margin::symmetric(10, 4))
            .font(font(15.))
            .text_color(TEXT)
            .hint_text(RichText::new(hint).color(MUTED))
            .desired_width(f32::INFINITY),
    )
}
fn validation(key: &str, existing: impl Fn(&str) -> bool) -> Option<&'static str> {
    if key.is_empty() {
        None
    } else if existing(key) {
        Some("This property already exists.")
    } else if !valid_key(key) {
        Some("Choose a name using letters, numbers, spaces, hyphens or underscores.")
    } else {
        None
    }
}
fn add_button(ui: &mut Ui, r: Rect, enabled: bool) -> bool {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.place(
                r,
                Button::new(RichText::new("Add").font(bold(14.)).color(if enabled {
                    SIDE
                } else {
                    BODY
                }))
                .fill(if enabled { MINT } else { LINE })
                .stroke(Stroke::NONE)
                .corner_radius(6.),
            )
        })
        .inner;
    response.clicked()
}

pub fn add_field(ui: &mut Ui, existing: impl Fn(&str) -> bool) -> Option<String> {
    let id = ui.id().with("field-name");
    let mut name = ui.data_mut(|d| d.get_temp::<String>(id).unwrap_or_default());
    let r = slot(ui, 36.);
    let field = r.with_max_x(r.right() - 68.);
    ui.painter().rect_filled(field, 6., BG);
    let response = input(ui, field, id, &mut name, "New property");
    let key = name.trim();
    let issue = validation(key, existing);
    let enabled = !key.is_empty() && issue.is_none();
    let add = add_button(ui, r.with_min_x(r.right() - 60.), enabled);
    if let Some(msg) = issue {
        ui.label(RichText::new(msg).color(GOLD).size(13.));
    }
    if enabled && (add || (response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))) {
        ui.data_mut(|d| d.remove::<String>(id));
        ui.close();
        return Some(key.into());
    }
    ui.data_mut(|d| d.insert_temp(id, name));
    None
}
