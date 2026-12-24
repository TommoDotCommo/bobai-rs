use super::*;
use egui::{FontId, Id, Shape, Stroke};
use mechabob::{
    mentions::Names,
    model::{Def, State},
    second::Second,
};
pub(super) const ROSE: Color = Color::from_rgb(255, 137, 140);
/// Second to gold: support cards, and calls that could go either way.
pub(super) const SILVER: Color = Color::from_rgb(208, 220, 236);
pub(super) const MUTED: Color = Color::from_rgb(166, 179, 200);
/// One step above a panel: tiles, chips and the selected menu entry.
pub(super) const LIFT: Color = Color::from_rgb(41, 55, 80);
/// Names of cards, underlined like an engraving in brass.
const CARD: Color = Color::from_rgb(244, 212, 150);
const WHITE: Color = Color::from_rgb(237, 240, 246);
pub(super) fn init(ctx: &egui::Context, cat: &Catalog) {
    let index = Arc::new(Names::new(cat));
    ctx.data_mut(|d| d.insert_temp(Id::new("card names"), index));
}
fn request(ctx: &egui::Context, id: &str) {
    ctx.data_mut(|d| d.insert_temp(Id::new("preview card"), id.to_owned()));
    ctx.set_cursor_icon(egui::CursorIcon::Help);
}
pub(super) fn inspect(r: &egui::Response, id: &str) {
    if r.hovered() && !id.is_empty() {
        request(&r.ctx, id);
    }
}
pub(super) fn link_button(ui: &mut Panel, s: impl AsRef<str>) -> egui::Response {
    let s = s.as_ref();
    let r = ui.button(s);
    if r.hovered()
        && let Some(index) = index(ui)
        && let Some((_, id)) = index.find(s).first()
    {
        request(ui.ctx(), id);
    }
    r
}
fn index(ui: &Panel) -> Option<Arc<Names>> {
    ui.ctx().data(|d| d.get_temp(Id::new("card names")))
}
pub(super) fn rich(ui: &mut Panel, s: impl AsRef<str>) -> egui::Response {
    styled(ui, s, 16., WHITE)
}
pub(super) fn styled(
    ui: &mut Panel,
    s: impl AsRef<str>,
    size: f32,
    color: Color,
) -> egui::Response {
    let text = s.as_ref().replace('→', "to");
    let text = text.as_str();
    // Moves and other headlines use the title face.
    let font = if size >= 20. {
        display(size)
    } else {
        FontId::proportional(size)
    };
    let whole = |ui: &mut Panel| ui.label(Text::new(text).font(font.clone()).color(color));
    let Some(index) = index(ui) else {
        return whole(ui);
    };
    // The standalone tavern action also has an entry in the card catalogue.
    if text == "Refresh" {
        return whole(ui);
    }
    let found = index.find(text);
    static STATS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\b(?:tier [0-9]+|turn [0-9]+|T[0-9]+|[0-9]+(?:g| gold| HP| ATK)|HP [0-9]+)\b",
        )
        .unwrap()
    });
    if found.is_empty() && !STATS.is_match(text) {
        return whole(ui);
    }
    let mut job = egui::text::LayoutJob::default();
    let base = egui::TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    let link = egui::TextFormat {
        color: CARD,
        underline: Stroke::new(1.0_f32, Color::from_rgb(142, 104, 62)),
        ..base.clone()
    };
    let prose = |job: &mut egui::text::LayoutJob, part: &str| {
        let mut end = 0;
        for m in STATS.find_iter(part) {
            job.append(&part[end..m.start()], 0., base.clone());
            job.append(
                m.as_str(),
                0.,
                egui::TextFormat {
                    color: WHITE,
                    ..base.clone()
                },
            );
            end = m.end();
        }
        job.append(&part[end..], 0., base.clone());
    };
    let mut end = 0;
    for (range, _) in &found {
        prose(&mut job, &text[end..range.start]);
        job.append(&text[range.clone()], 0., link.clone());
        end = range.end;
    }
    prose(&mut job, &text[end..]);
    let (pos, galley, r) = egui::Label::new(job)
        .sense(egui::Sense::hover())
        .layout_in_ui(ui);
    if r.hovered()
        && let Some(p) = r.hover_pos()
    {
        let mut offset = 0;
        for row in &galley.rows {
            if row.rect.contains(p - pos.to_vec2()) {
                let x = p.x - pos.x;
                if let Some(i) = row
                    .glyphs
                    .iter()
                    .position(|g| g.pos.x <= x && x < g.pos.x + g.advance_width)
                {
                    let byte = text
                        .char_indices()
                        .nth(offset + i)
                        .map(|(i, _)| i)
                        .unwrap_or(text.len());
                    if let Some((_, id)) = found.iter().find(|(range, _)| range.contains(&byte)) {
                        request(ui.ctx(), id);
                    }
                }
                break;
            }
            offset += row.char_count_including_newline();
        }
    }
    ui.painter().galley(pos, galley, color);
    r
}
/// Left and right belong to the open preview while it has more cards to show.
pub(super) fn paging(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new("preview pages")))
        .unwrap_or(false)
}
pub(super) fn card_preview(ctx: &egui::Context, cat: &Catalog, art: &mut Art) {
    let hover_id = Id::new("active comparison");
    let Some(id) = ctx.data_mut(|d| d.remove_temp::<String>(Id::new("preview card"))) else {
        ctx.data_mut(|d| {
            d.remove::<(String, f64, bool)>(hover_id);
            d.insert_temp(Id::new("preview pages"), false);
        });
        return;
    };
    let (now, escape) = ctx.input(|i| (i.time, i.key_pressed(egui::Key::Escape)));
    let (wait, hidden) = ctx.data_mut(|data| {
        let state = data.get_temp_mut_or_default::<(String, f64, bool)>(hover_id);
        if state.0 != id {
            *state = (id.clone(), now, false);
        }
        state.2 |= escape;
        (now - state.1 < 0.16, state.2)
    });
    if hidden {
        return;
    }
    if wait && env::var_os("BOBAI_CENTRE_TEST").is_none() {
        ctx.request_repaint_after(Duration::from_millis(165));
        return;
    }

    let cards = cat.previews(&id);
    if cards.is_empty() {
        return;
    }
    let screen = ctx.screen_rect();
    let cols = ((screen.width() - 36.) / 185.).floor().clamp(2., 4.) as usize;
    let pages = cards.len().div_ceil(cols);
    ctx.data_mut(|d| d.insert_temp(Id::new("preview pages"), pages > 1));
    let page_id = Id::new(("family page", &id));
    let next = ctx.input(|i| i.key_pressed(egui::Key::ArrowRight));
    let previous = ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft));
    let page = ctx.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<usize>(page_id);
        *page = (*page + pages + usize::from(next) - usize::from(previous)) % pages;
        *page
    });
    let group = &cards[page * cols..cards.len().min((page + 1) * cols)];
    let n = group.len();
    let w = ((screen.width() - 36.) / n as f32 - 12.).min(if n == 1 { 284. } else { 252. });
    let Some(cursor) = ctx.pointer_hover_pos() else {
        return;
    };
    // Paint directly on the tooltip layer so a wide preview can never intercept
    // pointer events from the card underneath, even in a narrow window.
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        Id::new("card comparison"),
    ));
    let width = n as f32 * (w + 10.) + 4.;
    let left = if cursor.x + width + 16. <= screen.right() {
        cursor.x + 16.
    } else if cursor.x >= width + 16. {
        cursor.x - width - 16.
    } else {
        (screen.width() - width) / 2.
    };
    let footer = if pages > 1 { 28. } else { 0. };
    let mut header_h = 0_f32;
    let mut body_h = 0_f32;
    let mut image_h = 0_f32;
    let mut columns = vec![];
    for entry in group {
        let d = entry.card;
        let color = match entry.label {
            "Normal" | "Card" => MUTED,
            k if k.starts_with("Golden") => HONEY,
            _ => SILVER,
        };
        let layout =
            |s: String, size, color| painter.layout(s, FontId::proportional(size), color, w - 20.);
        let title = layout(d.name.clone(), 18., WHITE);
        let stats = layout(entry.stats(), 14., color);
        let text = layout(d.text.clone(), 15., WHITE);
        header_h = header_h.max(40. + title.size().y + stats.size().y);
        body_h = body_h.max(text.size().y + 22.);
        let tex = art
            .texture(ctx, &d.card_id)
            .map(|t| (t.id(), t.size_vec2()));
        if let Some((_, size)) = tex {
            image_h = image_h.max((w - 20.) * size.y / size.x);
        }
        columns.push((entry.label, color, title, stats, text, tex));
    }
    image_h = image_h
        .min(314.)
        .min((screen.height() - header_h - body_h - footer - 30.).max(0.));
    let height = header_h + body_h + image_h + footer + 14.;
    let top = if cursor.y + height + 14. < screen.bottom() {
        cursor.y + 14.
    } else {
        (cursor.y - height - 14.).max(5.)
    };
    let frame = egui::Rect::from_min_size(egui::pos2(left, top), vec2(width, height));
    painter.rect_filled(frame.expand(3.), 13., Color::from_black_alpha(90));
    painter.rect_filled(frame, 11., INK);
    painter.rect_stroke(
        frame,
        11.,
        Stroke::new(1.0_f32, EDGE_LINE),
        egui::StrokeKind::Inside,
    );
    for (i, (label, color, title, stats, text, tex)) in columns.into_iter().enumerate() {
        let origin = frame.min + vec2(7. + i as f32 * (w + 10.), 7.);
        let r = egui::Rect::from_min_size(origin, vec2(w, height - footer - 14.));
        painter.rect_filled(r, 8., SURFACE);
        painter.text(
            origin + vec2(10., 8.),
            egui::Align2::LEFT_TOP,
            label,
            FontId::proportional(13.5),
            color,
        );
        let y = 31. + title.size().y;
        painter.galley(origin + vec2(10., 28.), title, WHITE);
        painter.galley(origin + vec2(10., y), stats, color);
        if let Some((id, size)) = tex
            && image_h > 0.
        {
            let fitted = size * ((w - 20.) / size.x).min(image_h / size.y);
            let rect = egui::Rect::from_center_size(
                origin + vec2(w / 2., header_h + image_h / 2.),
                fitted,
            );
            painter.image(
                id,
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color::WHITE,
            );
        }
        let text_y = header_h + if tex.is_some() { image_h } else { 0. };
        painter.galley(origin + vec2(10., text_y + 6.), text, WHITE);
    }
    if pages > 1 {
        painter.text(
            frame.center_bottom() - vec2(0., 18.),
            egui::Align2::CENTER_CENTER,
            format!(
                "{} / {pages}    ·    Left and right arrows for more cards",
                page + 1
            ),
            FontId::proportional(14.),
            HONEY,
        );
    }
}
fn verdict(label: &str, value: &str) -> Color {
    match label {
        "Win" => AQUA,
        "Loss" => ROSE,
        "Errors" if value != "0" => ROSE,
        _ => WHITE,
    }
}
/// Large figures with their names below. No boxes: the figures carry the row.
pub(super) fn metrics(ui: &mut Panel, items: &[(&str, String)]) {
    let capacity = ((ui.available_width() + 8.) / 105.).floor().max(1.) as usize;
    let cols = items
        .len()
        .div_ceil(items.len().div_ceil(capacity).max(1))
        .max(1);
    let w = (ui.available_width() / cols as f32).min(170.);
    for items in items.chunks(cols) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), egui::Sense::hover());
        let p = ui.painter();
        for (i, (k, v)) in items.iter().enumerate() {
            let x = r.left() + i as f32 * w;
            p.text(
                egui::pos2(x, r.top() + 17.),
                egui::Align2::LEFT_CENTER,
                v,
                display(25.),
                verdict(k, v),
            );
            p.text(
                egui::pos2(x, r.top() + 42.),
                egui::Align2::LEFT_CENTER,
                k,
                FontId::proportional(13.5),
                MUTED,
            );
        }
    }
}
pub(super) fn chip(ui: &mut Panel, k: &str, v: impl ToString) {
    egui::Frame::new()
        .corner_radius(6)
        .fill(LIFT)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.label(Text::new(v.to_string()).size(14.5).color(WHITE));
        })
        .response
        .on_hover_text(k);
}
/// A number on the piece it belongs to in the game.
pub(super) enum Piece {
    Tier,
    Gold,
    Attack,
    Health,
}
/// The piece, and its name for anyone who does not know it yet.
pub(super) fn piece(ui: &mut Panel, kind: Piece, n: i32, name: &str) {
    let r = 11.5;
    let digits = n.max(0).to_string().len() as f32;
    let wide = r * 2. + (digits - 2.).max(0.) * 7. + 4.;
    let (area, res) = ui.allocate_exact_size(vec2(wide, 28.), egui::Sense::hover());
    let p = ui.painter();
    match kind {
        Piece::Tier => tier(p, area.center(), r * 0.86, n),
        Piece::Gold => coin(p, area.center(), r, n),
        Piece::Attack => gem(p, area.center(), r, n, ATTACK),
        Piece::Health => gem(p, area.center(), r, n, HEALTH),
    }
    if name.is_empty() {
        res.on_hover_text(match kind {
            Piece::Tier => "Tier",
            Piece::Gold => "Cost",
            Piece::Attack => "Attack",
            Piece::Health => "Health",
        });
    } else {
        ui.label(Text::new(name).size(14.5).color(MUTED));
    }
}
/// One line with everything you can spend or lose.
pub(super) fn resources(ui: &mut Panel, s: &State) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        if s.turn > 0 {
            ui.label(
                Text::new(format!("Turn {}", s.turn))
                    .font(display(18.))
                    .color(CREAM),
            );
            ui.add_space(10.);
        }
        let mut data = vec![
            (Piece::Tier, s.tavern_tier, "Tier"),
            (Piece::Gold, s.gold, "Gold"),
            (Piece::Health, s.hp(), "Health"),
        ];
        if let Some(cost) = s.tavern_upgrade_cost {
            data.push((Piece::Gold, cost, "Upgrade"));
        }
        for (kind, n, name) in data {
            piece(ui, kind, n, name);
            ui.add_space(10.);
        }
        if s.free_refreshes > 0 {
            let text = match s.free_refreshes {
                1 => "1 free refresh".to_owned(),
                n => format!("{n} free refreshes"),
            };
            ui.label(Text::new(text).size(14.5).color(HONEY));
        }
    });
}
/// One line about looking ahead, under the advisor's own move.
pub(super) fn second_ui(ui: &mut Panel, second: &Second) {
    ui.add_space(2.);
    match second {
        Second::Thinking => {
            ui.label(Text::new("Looking ahead…").size(14.5).color(MUTED));
        }
        Second::Same => {
            ui.label(Text::new("Looking ahead agrees").size(14.5).color(SPARK));
        }
        Second::Close => {
            let text = "Looking ahead finds nothing better";
            ui.label(Text::new(text).size(14.5).color(MUTED));
        }
        Second::Unsure(card) => {
            let text = format!("Cannot look ahead with {card}");
            ui.label(Text::new(text).size(14.5).color(MUTED));
        }
        Second::Other { action, gain, .. } => {
            let why = match gain {
                Some(n) => format!("Looking ahead · board {n}% stronger"),
                None => "Looking ahead".into(),
            };
            ui.label(Text::new(why).size(13.5).color(SPARK));
            styled(ui, &action.text, 17., CREAM);
        }
    }
}
/// Odds as one stacked bar with its numbers above.
pub(super) fn odds_bar(ui: &mut Panel, [w, t, l]: [i32; 3]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), egui::Sense::hover());
    let p = ui.painter();
    let parts = [("Win", w, AQUA), ("Tie", t, MUTED), ("Loss", l, ROSE)];
    for (i, (label, n, _)) in parts.iter().enumerate() {
        let (x, align) = match i {
            0 => (r.left(), egui::Align2::LEFT_CENTER),
            1 => (r.center().x, egui::Align2::CENTER_CENTER),
            _ => (r.right(), egui::Align2::RIGHT_CENTER),
        };
        p.text(
            egui::pos2(x, r.top() + 11.),
            align,
            format!("{label} {n}%"),
            if i == 1 {
                FontId::proportional(15.)
            } else {
                display(17.)
            },
            if i == 1 { MUTED } else { WHITE },
        );
    }
    let shown = parts.iter().filter(|x| x.1 > 0).count().max(1);
    let total = (w + t + l).max(1) as f32;
    let room = r.width() - 2. * (shown - 1) as f32;
    let mut x = r.left();
    for (_, n, color) in parts.into_iter().filter(|x| x.1 > 0) {
        let width = room * n as f32 / total;
        p.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, r.top() + 26.), vec2(width, 8.)),
            3.,
            color,
        );
        x += width + 2.;
    }
}
/// Page sections as underlined tabs. Returns the tab that was selected.
pub(super) fn tabs(ui: &mut Panel, names: &[&str], current: usize) -> Option<usize> {
    let mut picked = None;
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), egui::Sense::hover());
    let p = ui.painter();
    p.line_segment(
        [line.left_bottom(), line.right_bottom()],
        Stroke::new(1.0_f32, EDGE_LINE),
    );
    let mut x = line.left();
    for (i, name) in names.iter().enumerate() {
        let active = i == current;
        let font = display(17.);
        let size = p.layout_no_wrap((*name).into(), font.clone(), WHITE).size();
        let r = egui::Rect::from_min_size(egui::pos2(x, line.top()), vec2(size.x + 24., 36.));
        let hit = ui
            .interact(r, ui.id().with(("tab", names[0], i)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        p.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            name,
            font,
            if active {
                CREAM
            } else if hit.hovered() {
                WHITE
            } else {
                MUTED
            },
        );
        if active {
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(r.left() + 8., r.bottom() - 3.),
                    egui::pos2(r.right() - 8., r.bottom()),
                ),
                1.5,
                HONEY,
            );
        }
        if hit.clicked() {
            picked = Some(i);
        }
        x = r.right();
    }
    ui.add_space(6.);
    picked
}
/// A switch with a plain description. The whole row reacts to clicks.
pub(super) fn toggle(ui: &mut Panel, on: &mut bool, name: &str, detail: &str) -> bool {
    let width = ui.available_width();
    let p = ui.painter();
    let title = p.layout_no_wrap(name.into(), FontId::proportional(16.), WHITE);
    let text = p.layout(
        detail.into(),
        FontId::proportional(13.5),
        MUTED,
        width - 50.,
    );
    let height = title.size().y + text.size().y + 10.;
    let (r, res) = ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
    if res.clicked() {
        *on = !*on;
    }
    let how = ui.ctx().animate_bool(res.id, *on);
    let p = ui.painter();
    let track = egui::Rect::from_min_size(r.min + vec2(0., 6.), vec2(36., 20.));
    p.rect_filled(
        track,
        10.,
        Color::from_rgb(62, 80, 110).lerp_to_gamma(HONEY, how),
    );
    p.circle_filled(
        egui::pos2(track.left() + 10. + 16. * how, track.center().y),
        7.,
        MUTED.lerp_to_gamma(INK, how),
    );
    let at = r.min + vec2(48., 3.);
    let below = title.size().y + 1.;
    p.galley(at, title, WHITE);
    p.galley(at + vec2(0., below), text, MUTED);
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
/// One of a few large options. Returns true when it was picked.
pub(super) fn choice(ui: &mut Panel, on: bool, name: &str, detail: &str) -> bool {
    let width = ui.available_width();
    let p = ui.painter();
    let title = p.layout(name.into(), FontId::proportional(17.), WHITE, width - 48.);
    let text = p.layout(detail.into(), FontId::proportional(14.), MUTED, width - 24.);
    // Neighbors keep the same height whatever their text does.
    let lines = match width {
        _ if detail.is_empty() => 0.,
        360.0.. => 1.,
        _ => 3.,
    };
    let height = 26. + title.size().y + lines * 19.;
    let (r, res) = ui.allocate_exact_size(
        vec2(width, height.max(26. + title.size().y + text.size().y)),
        egui::Sense::click(),
    );
    let how = ui.ctx().animate_bool(res.id, on);
    let p = ui.painter();
    let fill = if res.hovered() { LIFT } else { INK };
    p.rect_filled(r, 8., fill.lerp_to_gamma(Color::from_rgb(66, 52, 44), how));
    p.rect_stroke(
        r,
        8.,
        Stroke::new(1. + how, EDGE_LINE.lerp_to_gamma(HONEY, how)),
        egui::StrokeKind::Inside,
    );
    let dot = egui::pos2(r.right() - 18., r.top() + 20.);
    p.circle_stroke(
        dot,
        7.,
        Stroke::new(1.5_f32, MUTED.lerp_to_gamma(HONEY, how)),
    );
    p.circle_filled(dot, 4. * how, HONEY);
    let at = r.min + vec2(12., 9.);
    let below = title.size().y + 4.;
    p.galley(at, title, WHITE);
    p.galley(at + vec2(0., below), text, MUTED);
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
/// A property that is on or off, as one word.
pub(super) fn flag(ui: &mut Panel, on: &mut bool, name: &str) -> bool {
    let hit = ui.selectable_label(*on, name).clicked();
    *on ^= hit;
    hit
}
/// A key as it appears on a keyboard.
pub(super) fn key(ui: &mut Panel, name: &str) {
    egui::Frame::new()
        .fill(LIFT)
        .stroke(Stroke::new(1.0_f32, EDGE_LINE))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| ui.label(Text::new(name).size(13.5).color(WHITE)));
}
pub(super) fn def_stats(ui: &mut Panel, d: &Def) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        if d.tier > 0 {
            piece(ui, Piece::Tier, d.tier, "");
        }
        if d.card_type == "MINION" {
            piece(ui, Piece::Attack, d.attack, "");
            piece(ui, Piece::Health, d.health, "");
        } else if d.is_pool_spell {
            piece(ui, Piece::Gold, d.cost, "");
        }
    });
}

pub(super) fn nav(ui: &mut Panel, i: usize, name: &str, active: bool, high: f32) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), high), egui::Sense::click());
    let p = ui.painter();
    let col = if active {
        HONEY
    } else if res.hovered() {
        CREAM
    } else {
        Color::from_rgb(196, 206, 222)
    };
    // Lamplight from the window's edge marks the open page.
    let lit = ui
        .ctx()
        .animate_bool(res.id, active)
        .max(if res.hovered() { 0.3 } else { 0. });
    if lit > 0. {
        let p = p.with_clip_rect(egui::Rect::EVERYTHING);
        let band = egui::Rect::from_min_max(r.left_top() - vec2(14., 0.), r.max);
        let light = Color::from_rgba_unmultiplied(236, 158, 74, 92);
        sweep(&p, band, light.gamma_multiply(lit), Color::TRANSPARENT);
        if active {
            p.rect_filled(
                egui::Rect::from_min_size(band.min, vec2(3., r.height())),
                0.,
                HONEY,
            );
        }
    }
    let c = egui::pos2(r.left() + 20., r.center().y);
    page_sign(p, i, c, col);
    if r.width() < 80. {
        return res
            .on_hover_text(name)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
    }
    p.text(
        c + vec2(18., 0.),
        egui::Align2::LEFT_CENTER,
        name,
        display(16.5),
        col,
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
/// The small sign of a page, drawn with a pen.
pub(super) fn page_sign(p: &egui::Painter, i: usize, c: egui::Pos2, col: Color) {
    let point = |x: f32, y: f32| c + vec2(x, y);
    let st = Stroke::new(1.65_f32, col);
    let line = |x, y, a, b| {
        p.line_segment([point(x, y), point(a, b)], st);
    };
    let frame = |x, y, w, h| {
        p.rect_stroke(
            egui::Rect::from_center_size(point(x, y), vec2(w, h)),
            2.,
            st,
            egui::StrokeKind::Inside,
        );
    };
    match i {
        // The tavern.
        0 => {
            line(-9.5, -0.5, 0., -8.5);
            line(0., -8.5, 9.5, -0.5);
            line(-6.5, -2., -6.5, 8.);
            line(6.5, -2., 6.5, 8.);
            line(-6.5, 8., 6.5, 8.);
            frame(0., 4.5, 5., 7.5);
        }
        1 => {
            p.circle_stroke(c, 8., st);
            p.circle_filled(c, 3., col);
        }
        2 => {
            p.circle_stroke(c, 9., st);
            p.add(Shape::convex_polygon(
                vec![point(-2., -4.), point(4., 0.), point(-2., 4.)],
                col,
                Stroke::NONE,
            ));
        }
        3 => {
            frame(2., 1., 13., 17.);
            line(-8., 5., -8., -9.);
            line(-8., -9., 4., -9.);
        }
        4 => {
            line(-8., 7., -8., -5.);
            line(-8., -5., 6., -5.);
            line(-8., 7., 6., 7.);
            for y in [-5., 7.] {
                p.circle_filled(point(6., y), 3., col);
            }
        }
        5 => {
            frame(0., -1., 20., 15.);
            line(-4., 9., 4., 9.);
        }
        6 => {
            for (x, y) in [(-7., 1.), (0., -7.), (7., -3.)] {
                line(x, y, x, 7.);
            }
        }
        8 => {
            line(-8., -8., 6., 6.);
            line(8., -8., -6., 6.);
            line(-8., 3., -3., 8.);
            line(8., 3., 3., 8.);
        }
        9 => {
            for x in [-5., 5.] {
                p.circle_stroke(point(x, 0.), 4.5, st);
            }
            line(-2., 0., 2., 0.);
        }
        // A page with writing on it.
        10 => {
            frame(0., 0., 15., 18.);
            line(-4., -4., 4., -4.);
            line(-4., 0., 4., 0.);
            line(-4., 4., 1., 4.);
        }
        // A stopwatch.
        11 => {
            p.circle_stroke(point(0., 1.5), 7.5, st);
            line(-2.5, -9., 2.5, -9.);
            line(0., -2., 0., 2.);
            line(0., 2., 3., 2.);
        }
        // Two rows of cards.
        12 => {
            for (x, y) in [(-6.5, -5.), (0., -5.), (6.5, -5.), (-3.5, 5.), (3.5, 5.)] {
                frame(x, y, 5., 8.);
            }
        }
        // A flag in the wind.
        13 => {
            line(-6., -9., -6., 9.);
            p.add(Shape::convex_polygon(
                vec![point(-6., -8.5), point(8., -4.), point(-6., 0.5)],
                col,
                Stroke::NONE,
            ));
        }
        _ => {
            p.circle_stroke(c, 9., st);
            line(-5., 0., -1., 4.);
            line(-1., 4., 5., -4.);
        }
    }
}
