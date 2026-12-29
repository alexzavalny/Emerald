use eframe::egui::*;
use std::sync::Arc;

/// Colors of the theme in use. Each names its dark and light value.
pub mod color {
    use eframe::egui::{Color32, Theme};
    use std::cell::Cell;

    thread_local!(static THEME: Cell<Theme> = const { Cell::new(Theme::Dark) });

    pub fn set(theme: Theme) {
        THEME.set(theme);
    }
    pub fn shade(dark: u32, light: u32) -> Color32 {
        let h = match THEME.get() {
            Theme::Dark => dark,
            Theme::Light => light,
        };
        Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
    }
    pub fn bg() -> Color32 {
        shade(0x171a1f, 0xffffff)
    }
    pub fn side() -> Color32 {
        shade(0x12151a, 0xf3f5f7)
    }
    pub fn line() -> Color32 {
        shade(0x2a2e34, 0xdfe3e8)
    }
    pub fn surface() -> Color32 {
        shade(0x22262d, 0xf8f9fb)
    }
    pub fn hover() -> Color32 {
        shade(0x272c33, 0xe9edf1)
    }
    pub fn active() -> Color32 {
        shade(0x19342f, 0xe0f4ec)
    }
    pub fn mint() -> Color32 {
        shade(0x64deb1, 0x0b7b57)
    }
    pub fn text() -> Color32 {
        shade(0xf0f2f5, 0x16191d)
    }
    pub fn body() -> Color32 {
        shade(0xcdd2da, 0x353b43)
    }
    pub fn muted() -> Color32 {
        shade(0x949eac, 0x5b6673)
    }
    pub fn dim() -> Color32 {
        shade(0x717c8a, 0x6b7582)
    }
    pub fn gold() -> Color32 {
        shade(0xeac079, 0x8a5a00)
    }
    pub fn lilac() -> Color32 {
        shade(0xb4a1ef, 0x6a4fc7)
    }
    pub fn blue() -> Color32 {
        shade(0x86b9ec, 0x2b6cb0)
    }
    pub fn red() -> Color32 {
        shade(0xff928c, 0xb8322a)
    }
    pub fn border() -> Color32 {
        shade(0x363e45, 0xcfd5dc)
    }
}
pub fn font(s: f32) -> FontId {
    FontId::proportional(s)
}
pub fn bold(s: f32) -> FontId {
    FontId::new(s, FontFamily::Name("strong".into()))
}

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut prop = fonts.families[&FontFamily::Proportional].clone();
    for (name, face, fallback) in [
        ("body", "Regular", "Arial"),
        ("strong", "Semibold", "Arial Bold"),
    ] {
        let mut list = prop.clone();
        let data = std::fs::read(format!("/Library/Fonts/SF-Pro-Text-{face}.otf")).or_else(|_| {
            std::fs::read(format!("/System/Library/Fonts/Supplemental/{fallback}.ttf"))
        });
        if let Ok(bytes) = data {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            list.insert(0, name.into());
        }
        if name == "body" {
            prop = list
        } else {
            fonts
                .families
                .insert(FontFamily::Name("strong".into()), list);
        }
    }
    fonts.families.insert(FontFamily::Proportional, prop);
    ctx.set_fonts(fonts);
    for theme in [Theme::Dark, Theme::Light] {
        color::set(theme);
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = vec2(0., 0.);
            s.spacing.button_padding = vec2(10., 6.);
            s.spacing.scroll = style::ScrollStyle::thin();
            s.visuals.panel_fill = color::bg();
            s.visuals.window_fill = color::surface();
            s.visuals.extreme_bg_color = color::side();
            s.visuals.widgets.noninteractive.fg_stroke.color = color::body();
            s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, color::line());
            s.visuals.widgets.inactive.fg_stroke.color = color::body();
            s.visuals.widgets.inactive.weak_bg_fill = color::line();
            s.visuals.widgets.hovered.weak_bg_fill = color::hover();
            s.visuals.window_stroke = Stroke::new(1.0_f32, color::shade(0x383e47, 0xcfd5dc));
            s.visuals.selection.bg_fill = color::shade(0x2c6054, 0xb5e3d0);
            s.visuals.selection.stroke = Stroke::new(1.70_f32, color::mint());
            s.visuals.text_cursor.stroke = Stroke::new(1.50_f32, color::mint());
            s.visuals.text_cursor.preview = false;
            s.text_styles.insert(TextStyle::Body, font(16.));
            s.text_styles.insert(TextStyle::Button, font(16.));
            s.animation_time = 0.1;
        });
    }
}

pub fn text(p: &Painter, pos: Pos2, s: &str, f: FontId, c: Color32) -> Rect {
    p.text(pos, Align2::LEFT_CENTER, s, f, c)
}
pub fn line(p: &Painter, a: Pos2, b: Pos2, c: Color32) {
    p.line_segment([a, b], (1., c));
}
pub fn slot(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_space(vec2(ui.available_width(), h)).1
}
pub fn rule(ui: &mut Ui, pad: f32) {
    let r = slot(ui, 1.);
    line(
        ui.painter(),
        r.left_center() + vec2(pad, 0.),
        r.right_center() - vec2(pad, 0.),
        color::line(),
    );
}
pub fn click(ui: &mut Ui, r: Rect, name: &str) -> Response {
    let res = ui
        .interact(r, ui.next_auto_id(), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    ui.skip_ahead_auto_ids(1);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, res.enabled(), name));
    res
}

pub fn icon(p: &Painter, mid: Pos2, s: f32, c: Color32, name: &str) {
    let k = s / 24.;
    let pt = |x: f32, y: f32| mid + vec2(x - 12., y - 12.) * k;
    let stroke = Stroke::new((1.85 * k).max(1.15), c);
    let path = |a: &[(i32, i32)]| {
        p.add(Shape::line(
            a.iter().map(|&(x, y)| pt(x as f32, y as f32)).collect(),
            stroke,
        ));
    };
    let circle = |x: f32, y: f32, r: f32| {
        p.circle_stroke(pt(x, y), r * k, stroke);
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h) * k),
            2.,
            stroke,
            StrokeKind::Middle,
        );
    };
    match name {
        "settings" => {
            path(&[(3, 7), (8, 7)]);
            path(&[(12, 7), (21, 7)]);
            path(&[(8, 5), (12, 5), (12, 9), (8, 9), (8, 5)]);
            path(&[(3, 17), (13, 17)]);
            path(&[(17, 17), (21, 17)]);
            path(&[(13, 15), (17, 15), (17, 19), (13, 19), (13, 15)]);
        }
        "spark" => {
            path(&[
                (10, 4),
                (12, 11),
                (19, 13),
                (12, 15),
                (10, 22),
                (8, 15),
                (1, 13),
                (8, 11),
                (10, 4),
            ]);
            path(&[(19, 2), (19, 8)]);
            path(&[(16, 5), (22, 5)]);
        }
        "table" => {
            rect(2., 3., 20., 18.);
            path(&[(2, 9), (22, 9)]);
            path(&[(2, 15), (22, 15)]);
            path(&[(9, 3), (9, 21)]);
        }
        "image" => {
            rect(2., 3., 20., 18.);
            circle(8., 9., 2.);
            path(&[(3, 18), (8, 14), (11, 16), (16, 11), (22, 17)]);
        }
        "plus" => {
            path(&[(4, 12), (20, 12)]);
            path(&[(12, 4), (12, 20)]);
        }
        "search" => {
            circle(10., 10., 7.5);
            path(&[(16, 16), (22, 22)]);
        }
        "calendar" => {
            rect(3., 5., 18., 16.);
            path(&[(7, 2), (7, 8)]);
            path(&[(17, 2), (17, 8)]);
            path(&[(3, 10), (21, 10)]);
            path(&[(7, 15), (10, 15)]);
        }
        "graph" => {
            circle(12., 5., 3.);
            circle(5., 18., 3.);
            circle(19., 18., 3.);
            path(&[(10, 7), (6, 15)]);
            path(&[(14, 7), (18, 15)]);
            path(&[(8, 18), (16, 18)]);
        }
        "file" => {
            path(&[(5, 2), (14, 2), (20, 8), (20, 22), (5, 22), (5, 2)]);
            path(&[(14, 2), (14, 8), (20, 8)]);
            path(&[(8, 12), (16, 12)]);
            path(&[(8, 16), (16, 16)]);
        }
        "folder" => {
            path(&[(2, 5), (9, 5), (12, 8), (22, 8), (22, 20), (2, 20), (2, 5)]);
        }
        "newfolder" => {
            use epaint::tessellator::path::add_circle_quadrant;
            let mut outline = vec![pt(8., 4.), pt(11., 7.)];
            add_circle_quadrant(&mut outline, pt(19.5, 9.5), 2.5 * k, 3.);
            add_circle_quadrant(&mut outline, pt(19.5, 17.5), 2.5 * k, 0.);
            add_circle_quadrant(&mut outline, pt(4.5, 17.5), 2.5 * k, 1.);
            add_circle_quadrant(&mut outline, pt(4.5, 6.5), 2.5 * k, 2.);
            p.add(Shape::closed_line(outline, stroke));
            p.line_segment([pt(8.5, 13.5), pt(15.5, 13.5)], stroke);
            p.line_segment([pt(12., 10.), pt(12., 17.)], stroke);
        }
        "vault" => {
            path(&[(2, 8), (12, 3), (22, 8), (12, 13), (2, 8)]);
            path(&[(2, 12), (12, 17), (22, 12)]);
            path(&[(2, 16), (12, 21), (22, 16)]);
        }
        "left" => path(&[(15, 5), (8, 12), (15, 19)]),
        "right" => path(&[(9, 5), (16, 12), (9, 19)]),
        "down" => path(&[(5, 9), (12, 16), (19, 9)]),
        "back" => {
            path(&[(11, 5), (4, 12), (11, 19)]);
            path(&[(4, 12), (21, 12)]);
        }
        "next" => {
            path(&[(13, 5), (20, 12), (13, 19)]);
            path(&[(20, 12), (3, 12)]);
        }
        "panels" | "side" => {
            rect(2., 3., 20., 18.);
            let x = if name == "side" { 9 } else { 15 };
            path(&[(x, 3), (x, 21)]);
        }
        "outline" => {
            for y in [6, 12, 18] {
                path(&[(8, y), (22, y)]);
                p.circle_filled(pt(3., y as f32), k * 1.6, c);
            }
        }
        "star" | "fav" => {
            let mut pts: Vec<_> = (0..10)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 5.;
                    mid + vec2(a.sin(), -a.cos()) * k * if i % 2 == 0 { 10.5 } else { 5.35 }
                })
                .collect();
            if name == "fav" {
                for i in 0..10 {
                    p.add(Shape::convex_polygon(
                        vec![mid, pts[i], pts[(i + 1) % 10]],
                        c,
                        Stroke::NONE,
                    ));
                }
            }
            pts.push(pts[0]);
            p.add(Shape::line(pts, stroke));
        }
        "more" => {
            for x in [4., 12., 20.] {
                p.circle_filled(pt(x, 12.), 1.8 * k, c);
            }
        }
        "handle" => {
            for x in [9., 15.] {
                for y in [5., 12., 19.] {
                    p.circle_filled(pt(x, y), 1.85 * k, c);
                }
            }
        }
        "reload" => {
            let arc = (0..=20)
                .map(|i| {
                    let a = (-45. + 15. * i as f32).to_radians();
                    pt(12. + 8.5 * a.cos(), 12. - 8.5 * a.sin())
                })
                .collect();
            p.add(Shape::line(arc, stroke));
            path(&[(20, 12), (20, 18), (14, 18)]);
        }
        "check" => path(&[(4, 12), (10, 18), (20, 6)]),
        "expand" => {
            path(&[(14, 4), (20, 4), (20, 10)]);
            path(&[(4, 14), (4, 20), (10, 20)]);
            path(&[(20, 4), (4, 20)]);
        }
        "link" => {
            path(&[(10, 8), (14, 4), (18, 3), (21, 6), (20, 10), (16, 14)]);
            path(&[(8, 10), (4, 14), (3, 18), (6, 21), (10, 20), (14, 16)]);
            path(&[(8, 16), (16, 8)]);
        }
        "edit" => {
            path(&[(4, 16), (17, 3), (21, 7), (8, 20), (3, 21), (4, 16)]);
            path(&[(14, 6), (18, 10)]);
        }
        "code" => {
            path(&[(7, 6), (1, 12), (7, 18)]);
            path(&[(17, 6), (23, 12), (17, 18)]);
            path(&[(14, 3), (10, 21)]);
        }
        "copy" => {
            rect(8., 8., 13., 13.);
            path(&[(4, 16), (3, 16), (3, 3), (16, 3), (16, 5)]);
        }
        "trash" => {
            path(&[(5, 6), (6, 21), (18, 21), (19, 6)]);
            path(&[(2, 6), (22, 6)]);
            path(&[(9, 6), (9, 3), (15, 3), (15, 6)]);
        }
        "refresh" => {
            let arc = (25..=315).step_by(10).map(|degrees| {
                pt(11.5, 12.) + Vec2::angled((degrees as f32).to_radians()) * (9. * k)
            });
            p.add(Shape::line(arc.chain([pt(21., 9.)]).collect(), stroke));
            path(&[(21, 3), (21, 9), (15, 9)]);
        }
        "close" => {
            path(&[(5, 5), (19, 19)]);
            path(&[(19, 5), (5, 19)]);
        }
        "help" => {
            circle(12., 12., 10.);
            p.text(mid, Align2::CENTER_CENTER, "?", bold(16. * k), c);
        }
        _ => {}
    }
}

pub fn tool(ui: &mut Ui, pos: Pos2, name: &str, hint: &str, c: Color32) -> Response {
    let r = Rect::from_center_size(pos, vec2(29., 29.));
    let res = click(ui, r, hint);
    if res.hovered() {
        ui.painter().rect_filled(r, 6., color::hover());
    }
    icon(
        ui.painter(),
        pos,
        18.,
        if res.hovered() && c == color::muted() {
            color::text()
        } else {
            c
        },
        name,
    );
    res.on_hover_text(hint)
}

pub fn row(ui: &mut Ui, name: &str, label: &str, key: &str, selected: bool) -> Response {
    let r = slot(ui, 34.);
    let res = click(ui, r, label);
    let c = if selected {
        color::mint()
    } else if name == "trash" {
        color::red()
    } else if res.hovered() {
        color::text()
    } else {
        color::body()
    };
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
    let pos = r.left_center();
    icon(p, pos + vec2(18., 0.), 18., c, name);
    let key_rect = p.text(
        r.right_center() - vec2(10., 0.),
        Align2::RIGHT_CENTER,
        key,
        font(14.),
        color::muted(),
    );
    text(
        &p.with_clip_rect(r.with_max_x(key_rect.left() - 4.)),
        pos + vec2(36., 0.),
        label,
        font(16.),
        c,
    );
    res
}

pub fn popup() -> Frame {
    Frame::new()
        .fill(color::surface())
        .stroke(Stroke::new(1.0_f32, color::shade(0x3a4048, 0xcfd5dc)))
        .corner_radius(10)
        .inner_margin(6)
        .shadow(Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 1,
            color: color::shade(0x000000, 0x4a5563).gamma_multiply(1. / 3.),
        })
}

pub fn input(ui: &mut Ui, edit: TextEdit) -> Response {
    Frame::new()
        .fill(color::bg())
        .stroke(Stroke::new(1.0_f32, color::shade(0x414852, 0xc3cad2)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(13, 12))
        .show(ui, |ui| {
            ui.add(
                edit.frame(false)
                    .margin(0)
                    .desired_width(f32::INFINITY)
                    .font(font(16.)),
            )
        })
        .inner
}

pub fn primary(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        Button::new(RichText::new(label).font(bold(14.)).color(color::bg()))
            .fill(color::mint())
            .corner_radius(8)
            .min_size(vec2(104., 32.)),
    )
}
