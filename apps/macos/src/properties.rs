use crate::style::*;
use eframe::egui::*;
pub use emerald_core::properties::*;

pub fn show(props: &mut Properties, ui: &mut Ui, crlf: bool, draft: &mut Option<Draft>) -> bool {
    if props.locked {
        ui.colored_label(color::muted(), "Complex properties · edit in source view");
        return false;
    }
    if props.fields.is_empty() && draft.is_none() {
        return false;
    }
    let mut edit = None;
    let label_width = (ui.available_width() * 0.32).min(178.);
    for (key, value) in &props.fields {
        let r = slot(ui, 34.);
        let hover = ui.rect_contains_pointer(r);
        if hover {
            ui.painter().rect_filled(r, 6., color::surface());
        }
        let split = r.left() + label_width;
        text(
            &ui.painter().with_clip_rect(r.with_max_x(split - 6.)),
            r.left_center() + vec2(10., 0.),
            key,
            font(14.),
            color::muted(),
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
                color::muted(),
            )
            .clicked()
        {
            edit = Some((key.clone(), None));
        }
    }
    if let Some(d) = draft {
        if !props.fields.is_empty() {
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
            (
                1.,
                if focused {
                    color::shade(0x407466, 0x5fb394)
                } else {
                    color::line()
                },
            ),
            StrokeKind::Inside,
        );
        line(
            ui.painter(),
            pos2(split, r.top() + 10.),
            pos2(split, r.bottom() - 10.),
            color::line(),
        );
        let key = d.name.trim();
        let issue = validation(key, |k| props.fields.contains_key(k));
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
            color::muted(),
        )
        .clicked();
        if let Some(msg) = issue {
            ui.add_space(5.);
            ui.label(RichText::new(msg).color(color::gold()).size(13.));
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
        props.set(&key, val.as_deref(), crlf);
        true
    } else {
        false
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
            .text_color(color::text())
            .hint_text(RichText::new(hint).color(color::muted()))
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
                    color::side()
                } else {
                    color::body()
                }))
                .fill(if enabled {
                    color::mint()
                } else {
                    color::line()
                })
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
    ui.painter().rect_filled(field, 6., color::bg());
    let response = input(ui, field, id, &mut name, "New property");
    let key = name.trim();
    let issue = validation(key, existing);
    let enabled = !key.is_empty() && issue.is_none();
    let add = add_button(ui, r.with_min_x(r.right() - 60.), enabled);
    if let Some(msg) = issue {
        ui.label(RichText::new(msg).color(color::gold()).size(13.));
    }
    if enabled && (add || (response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))) {
        ui.data_mut(|d| d.remove::<String>(id));
        ui.close();
        return Some(key.into());
    }
    ui.data_mut(|d| d.insert_temp(id, name));
    None
}
