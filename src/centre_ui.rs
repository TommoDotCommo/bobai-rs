use super::*;
use bobai::{
    mentions::Names,
    model::{Def, State},
};
use egui::{FontId, Id, Shape, Stroke};
pub(super) const ROSE: Color = Color::from_rgb(255, 133, 149);
pub(super) const LILAC: Color = Color::from_rgb(192, 166, 255);
pub(super) const BLUE: Color = Color::from_rgb(121, 201, 255);
pub(super) const MUTED: Color = Color::from_rgb(184, 176, 207);
/// One step above a panel: tiles, chips and the selected menu entry.
pub(super) const LIFT: Color = Color::from_rgb(45, 40, 66);
const CARD: Color = Color::from_rgb(128, 221, 255);
const WHITE: Color = Color::from_rgb(241, 246, 255);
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
    let Some(index) = index(ui) else {
        return ui.label(text);
    };
    // The standalone tavern action also has an entry in the card catalogue.
    if text == "Refresh" {
        return ui.label(Text::new(text).size(size).color(color));
    }
    let found = index.find(text);
    static STATS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\b(?:tier [0-9]+|turn [0-9]+|T[0-9]+|[0-9]+(?:g| gold| HP| ATK)|HP [0-9]+)\b",
        )
        .unwrap()
    });
    if found.is_empty() && !STATS.is_match(text) {
        return ui.label(Text::new(text).size(size).color(color));
    }
    let mut job = egui::text::LayoutJob::default();
    let base = egui::TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    let link = egui::TextFormat {
        color: CARD,
        underline: Stroke::new(1.0_f32, Color::from_rgb(61, 139, 177)),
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
            _ => LILAC,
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
            label.to_uppercase(),
            FontId::proportional(13.),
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
/// Icons keep the game's own colors. Text stays neutral unless it is a result.
fn tone(label: &str) -> Color {
    match label {
        "HP" => ROSE,
        "Gold" | "Cost" | "Level" | "Refresh spend" => HONEY,
        "ATK" => Color::from_rgb(255, 170, 103),
        _ => MUTED,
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
fn icon(ui: &mut Panel, label: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.46;
    let point = |x: f32, y: f32| c + vec2(x * r, y * r);
    let col = tone(label);
    let line = Stroke::new(1.6_f32, INK);
    let poly = |coords: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(
            coords.iter().map(|(x, y)| point(*x, *y)).collect(),
            col,
            Stroke::NONE,
        ));
    };
    match label {
        "HP" => {
            for x in [-0.43, 0.43] {
                p.circle_filled(point(x, -0.28), r * 0.56, col);
            }
            poly(&[(-0.91, 0.), (0., -0.36), (0.91, 0.), (0., 0.95)]);
        }
        "Gold" | "Cost" | "Level" | "Refresh spend" => {
            p.circle_filled(c, r, col);
            p.circle_stroke(c, r * 0.72, Stroke::new(1.0_f32, INK));
            p.line_segment([point(0., -0.39), point(0., 0.39)], line);
        }
        "Tier" => {
            poly(&[
                (-1., -0.27),
                (-0.55, -0.86),
                (0.55, -0.86),
                (1., -0.27),
                (0., 1.),
            ]);
            p.line_segment([point(-0.84, -0.24), point(0.84, -0.24)], line);
            for x in [-0.38, 0.38] {
                p.line_segment([point(x, -0.22), point(0., 0.8)], Stroke::new(1.0_f32, INK));
            }
        }
        "Turn" => {
            p.circle_stroke(c, r * 0.87, Stroke::new(2.0_f32, col));
            p.line_segment([point(0., -0.55), c], Stroke::new(2.0_f32, col));
            p.line_segment([c, point(0.45, 0.25)], Stroke::new(2.0_f32, col));
        }
        "ATK" => {
            poly(&[
                (-0.62, 0.25),
                (0.53, -0.9),
                (0.97, -0.96),
                (0.87, -0.48),
                (-0.24, 0.64),
            ]);
            for (a, b) in [((-0.86, 0.07), (-0.04, 0.9)), ((-0.4, 0.45), (-0.94, 0.98))] {
                p.line_segment(
                    [point(a.0, a.1), point(b.0, b.1)],
                    Stroke::new(2.0_f32, col),
                );
            }
        }
        _ => {
            for x in [-0.35, 0.1] {
                let rr = egui::Rect::from_center_size(point(x, x * 0.65), vec2(r * 1.22, r * 1.55));
                p.rect_filled(rr, 2., INK);
                p.rect_stroke(rr, 2., Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            }
        }
    }
}
fn has_icon(k: &str) -> bool {
    matches!(
        k,
        "HP" | "Tier"
            | "Gold"
            | "Cost"
            | "Level"
            | "Refresh spend"
            | "ATK"
            | "Turn"
            | "Hand"
            | "Cards"
            | "Board"
    )
}
pub(super) fn metrics(ui: &mut Panel, items: &[(&str, String)]) {
    let capacity = ((ui.available_width() + 8.) / 105.).floor().max(1.) as usize;
    let cols = items
        .len()
        .div_ceil(items.len().div_ceil(capacity).max(1))
        .max(1);
    let w = ((ui.available_width() + 8.) / cols as f32 - 8.).min(230.);
    for items in items.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            for (k, v) in items {
                egui::Frame::new()
                    .fill(LIFT)
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(11, 8))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w - 22.);
                            ui.spacing_mut().item_spacing.y = 1.;
                            ui.label(Text::new(*k).size(13.5).color(MUTED));
                            ui.label(Text::new(v).font(display(21.)).color(verdict(k, v)));
                        });
                    });
            }
        });
    }
}
pub(super) fn chip(ui: &mut Panel, k: &str, v: impl ToString) {
    egui::Frame::new()
        .corner_radius(6)
        .fill(LIFT)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                if has_icon(k) {
                    icon(ui, k, 14.);
                }
                ui.label(Text::new(v.to_string()).size(14.5).color(WHITE));
            });
        })
        .response
        .on_hover_text(k);
}
/// One line with everything you can spend or lose.
pub(super) fn resources(ui: &mut Panel, s: &State) {
    let mut data = vec![];
    if s.turn > 0 {
        data.push(("Turn", s.turn.to_string()));
    }
    data.extend([
        ("Tier", s.tavern_tier.to_string()),
        ("Gold", s.gold.to_string()),
        ("HP", s.hp().to_string()),
    ]);
    if let Some(cost) = s.tavern_upgrade_cost {
        data.push(("Upgrade", format!("{cost}g")));
    }
    if s.free_refreshes > 0 {
        data.push(("Free refreshes", s.free_refreshes.to_string()));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        for (i, (k, v)) in data.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(9.);
            }
            if has_icon(k) {
                icon(ui, k, 15.);
            }
            ui.label(Text::new(k).size(14.5).color(MUTED));
            ui.label(Text::new(v).size(16.).strong().color(WHITE));
        }
    });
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
        let font = FontId::proportional(16.);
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
            if active || hit.hovered() {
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
                AQUA,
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
        Color::from_rgb(74, 66, 98).lerp_to_gamma(AQUA, how),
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
    p.rect_filled(r, 9., fill.lerp_to_gamma(Color::from_rgb(33, 58, 62), how));
    p.rect_stroke(
        r,
        9.,
        Stroke::new(1. + how, EDGE_LINE.lerp_to_gamma(AQUA, how)),
        egui::StrokeKind::Inside,
    );
    let dot = egui::pos2(r.right() - 18., r.top() + 20.);
    p.circle_stroke(
        dot,
        7.,
        Stroke::new(1.5_f32, MUTED.lerp_to_gamma(AQUA, how)),
    );
    p.circle_filled(dot, 4. * how, AQUA);
    let at = r.min + vec2(12., 9.);
    let below = title.size().y + 4.;
    p.galley(at, title, WHITE);
    p.galley(at + vec2(0., below), text, MUTED);
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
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
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        if d.tier > 0 {
            chip(ui, "Tier", format!("Tier {}", d.tier));
        }
        if d.card_type == "MINION" {
            chip(ui, "ATK", d.attack);
            chip(ui, "HP", d.health);
        } else if d.is_pool_spell {
            chip(ui, "Cost", d.cost);
        }
    });
}

pub(super) fn nav(ui: &mut Panel, i: usize, name: &str, active: bool, high: f32) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), high), egui::Sense::click());
    let p = ui.painter();
    let col = if active || res.hovered() {
        WHITE
    } else {
        MUTED
    };
    if active || res.hovered() {
        p.rect_filled(r, 8., if active { LIFT } else { SURFACE });
    }
    if active {
        p.rect_filled(
            egui::Rect::from_min_size(r.left_center() - vec2(0., 9.), vec2(3., 18.)),
            1.5,
            AQUA,
        );
    }
    let c = egui::pos2(r.left() + 20., r.center().y);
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
        0 => {
            for x in [-5., 5.] {
                for y in [-5., 5.] {
                    frame(x, y, 8., 8.);
                }
            }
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
        _ => {
            p.circle_stroke(c, 9., st);
            line(-5., 0., -1., 4.);
            line(-1., 4., 5., -4.);
        }
    }
    if r.width() < 80. {
        return res
            .on_hover_text(name)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
    }
    p.text(
        point(18., 0.),
        egui::Align2::LEFT_CENTER,
        name,
        FontId::proportional(15.),
        col,
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
