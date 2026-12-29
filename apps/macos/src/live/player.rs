use super::card::paragraph;
use super::*;

fn federation(code: &str) -> (&str, usize) {
    include_str!("../../../../assets/flags/federations.tsv")
        .lines()
        .find_map(|line| {
            let (id, rest) = line.split_once('\t')?;
            if code != id {
                return None;
            }
            let (name, row) = rest.split_once('\t')?;
            Some((name, row.parse().ok()?))
        })
        .unwrap_or((code, 0))
}

// Keep only the 32-pixel flags we actually display on the GPU.
fn flag(ctx: &Context, row: usize) -> TextureHandle {
    let key = Id::new(("fide flag", row));
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return texture;
    }
    static FLAGS: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let flags = FLAGS.get_or_init(|| {
        image::load_from_memory(include_bytes!("../../../../assets/flags/flags32.png"))
            .unwrap()
            .into_rgba8()
    });
    let offset = row * 32 * 32 * 4;
    let data =
        ColorImage::from_rgba_unmultiplied([32, 32], &flags.as_raw()[offset..offset + 32 * 32 * 4]);
    let texture = ctx.load_texture("federation", data, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, texture.clone()));
    texture
}

pub(super) fn draw(
    ui: &Ui,
    p: &Painter,
    inner: Rect,
    reference: LiveBlockRef,
    entry: &Entry,
) -> Rect {
    let mut body = inner;
    let player = match &entry.card {
        Some(Card::Player(player)) => Some(player),
        _ => None,
    };
    let name = player
        .map(|p| p.display_name())
        .unwrap_or_else(|| reference.label.to_owned());
    if inner.width() > 365. {
        let photo = Rect::from_min_size(inner.left_top(), vec2(132., 132.));
        if let Some(texture) = &entry.artwork {
            Image::new(texture).corner_radius(9).paint_at(ui, photo);
            if let Some(credit) = player.and_then(|m| m.photo.as_ref()?.credit.as_ref()) {
                let r = inner
                    .with_min_y(photo.bottom() + 6.)
                    .with_max_x(photo.right());
                paragraph(p, r, &format!("© {credit}"), font(11.), color::muted(), 1);
                ui.interact(r, ui.id().with("credit"), Sense::hover())
                    .on_hover_text(credit);
            }
        } else {
            p.rect_filled(photo, 9., color::active());
            let initials: String = name
                .split_whitespace()
                .filter_map(|s| s.chars().next())
                .take(2)
                .collect();
            p.text(
                photo.center(),
                Align2::CENTER_CENTER,
                initials,
                bold(36.),
                color::mint(),
            );
        }
        body.min.x += 150.;
    }
    let at = |y: f32| body.with_min_y(body.top() + y);
    let mut heading = body;
    if let Some(title) = player
        .and_then(|m| m.title.as_deref())
        .filter(|s| !s.is_empty())
    {
        let width = if title.len() > 2 { 42. } else { 34. };
        let badge = Rect::from_min_size(body.left_top() + vec2(0., 2.), vec2(width, 23.));
        p.rect_filled(badge, 5., color::active());
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            title,
            bold(13.),
            color::mint(),
        );
        heading.min.x += width + 9.;
    }
    paragraph(p, heading, &name, bold(21.), color::text(), 1);
    let Some(player) = player else {
        paragraph(
            p,
            at(45.),
            entry.error.unwrap_or("Loading player…"),
            font(15.),
            color::muted(),
            3,
        );
        return body;
    };
    let (country, row) = federation(player.federation.as_deref().unwrap_or(""));
    let mut info = at(34.);
    if row > 0 {
        Image::new(&flag(ui.ctx(), row)).paint_at(
            ui,
            Rect::from_min_size(info.left_top() - vec2(0., 3.), vec2(24., 24.)),
        );
        info.min.x += 31.;
    }
    let mut facts = Vec::new();
    if !country.is_empty() {
        facts.push(country.to_owned())
    }
    if let Some(year) = player.year.filter(|v| *v > 0) {
        facts.push(format!("Born {year}"))
    }
    facts.push(format!("ID {}", player.id));
    paragraph(p, info, &facts.join("  ·  "), font(14.), color::muted(), 1);
    let width = body.width() / 3.;
    for (i, (label, rating)) in [
        ("Classical", player.standard),
        ("Rapid", player.rapid),
        ("Blitz", player.blitz),
    ]
    .into_iter()
    .enumerate()
    {
        let x = body.left() + i as f32 * width;
        if i > 0 {
            line(
                p,
                pos2(x, body.top() + 77.),
                pos2(x, body.top() + 121.),
                color::line(),
            )
        }
        let center = pos2(x + width / 2., body.top() + 84.);
        p.text(
            center,
            Align2::CENTER_CENTER,
            label,
            font(if width < 68. { 11. } else { 13. }),
            color::muted(),
        );
        let value = rating
            .filter(|v| *v > 0)
            .map_or_else(|| "—".into(), |v| v.to_string());
        p.text(
            center + vec2(0., 27.),
            Align2::CENTER_CENTER,
            value,
            bold(if width < 68. { 17. } else { 23. }),
            color::text(),
        );
    }
    body
}

#[test]
fn federation_lookup_and_sprite() {
    assert_eq!(federation("LAT").0, "Latvia");
    assert_eq!(federation("NOR").0, "Norway");
    assert_eq!(federation("XYZ"), ("XYZ", 0));
    let ctx = Context::default();
    assert_eq!(flag(&ctx, federation("NOR").1).size(), [32, 32]);
}
