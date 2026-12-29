use super::card::paragraph;
use super::*;

const ROW: f32 = 25.;
const TOP: f32 = 124.;

pub(super) fn height(entry: Option<&Entry>) -> f32 {
    match entry.and_then(|e| e.card.as_ref()) {
        // The rows sit between the summary and the link line, inside the card's padding.
        Some(Card::Standing(s)) => 28. + TOP + s.games().len() as f32 * ROW + 30.,
        _ => 190.,
    }
}

pub(super) fn draw(p: &Painter, body: Rect, reference: LiveBlockRef, entry: &Entry) -> Rect {
    let at = |y: f32| body.with_min_y(body.top() + y);
    let Some(Card::Standing(s)) = &entry.card else {
        paragraph(p, body, reference.label, bold(21.), color::text(), 1);
        let status = entry.error.unwrap_or("Loading results…");
        paragraph(p, at(45.), status, font(15.), color::muted(), 3);
        return body;
    };
    let player = s.player.as_ref();
    paragraph(p, body, &s.name(), bold(21.), color::text(), 1);
    let facts = [
        player.and_then(|p| p.title.as_deref()),
        player.and_then(|p| p.federation.as_deref()),
        s.tournament.as_ref().map(|t| t.name.as_str()),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("  ·  ");
    paragraph(p, at(30.), &facts, font(14.), color::muted(), 1);
    let width = body.width() / 3.;
    let number = |n: Option<u32>| n.filter(|n| *n > 0).map(|n| n.to_string());
    for (i, (label, value)) in [
        ("Score", s.score()),
        ("Rank", number(s.rank())),
        (
            "Performance",
            number(player.and_then(|p| p.performance_rating).map(u32::from)),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let x = body.left() + i as f32 * width;
        if i > 0 {
            line(
                p,
                pos2(x, body.top() + 62.),
                pos2(x, body.top() + 106.),
                color::line(),
            )
        }
        let center = pos2(x + width / 2., body.top() + 69.);
        let middle = Align2::CENTER_CENTER;
        p.text(center, middle, label, font(13.), color::muted());
        let value = value.unwrap_or_else(|| "—".into());
        p.text(
            center + vec2(0., 27.),
            middle,
            value,
            bold(21.),
            color::text(),
        );
    }
    for (i, game) in s.games().iter().enumerate() {
        let r = Rect::from_min_size(
            body.left_top() + vec2(0., TOP + i as f32 * ROW),
            vec2(body.width(), ROW),
        );
        line(p, r.left_top(), r.right_top(), color::line());
        let y = r.center().y;
        if let Some(round) = game.round {
            let pos = pos2(r.left() + 20., y);
            p.text(pos, Align2::RIGHT_CENTER, round, font(13.), color::muted());
        }
        if let Some(side) = &game.color {
            let fill = if side == "white" {
                Color32::WHITE
            } else {
                Color32::BLACK
            };
            p.circle(pos2(r.left() + 36., y), 5., fill, (1., color::dim()));
        }
        let name = Rect::from_min_max(
            pos2(r.left() + 52., r.top() + 3.),
            pos2(r.right() - 94., r.bottom()),
        );
        paragraph(p, name, &game.opponent_name, font(14.), color::body(), 1);
        let rating = game.opponent_rating.filter(|n| *n > 0);
        p.text(
            pos2(r.right() - 42., y),
            Align2::RIGHT_CENTER,
            rating.map_or_else(|| "—".into(), |n| n.to_string()),
            font(13.),
            color::muted(),
        );
        let (result, color) = match game.result.as_deref() {
            Some("0.5") => ("½", color::body()),
            Some(s @ ("1" | "+")) => (s, color::mint()),
            Some(s @ ("0" | "-")) => (s, color::red()),
            Some(s) => (s, color::body()),
            None => ("—", color::dim()),
        };
        let pos = pos2(r.right() - 12., y);
        p.text(pos, Align2::CENTER_CENTER, result, bold(14.), color);
    }
    body
}
