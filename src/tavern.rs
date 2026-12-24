//! Shared artwork, type and interactive match history for the desktop client.
use super::*;
use egui::{Align2, FontFamily, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, pos2};
use mechabob::insights;
/// Titles and names. Body text stays a shade cooler.
pub(super) const CREAM: Color = Color::from_rgb(249, 236, 214);
pub(super) const EDGE_LINE: Color = Color::from_rgb(57, 73, 101);
pub(super) const SIDE: Color = Color::from_rgb(17, 25, 43);
/// Thin lines on iron and wood.
pub(super) const COPPER: Color = Color::from_rgb(176, 110, 62);
/// Paper for things worth remembering, and the ink on it.
pub(super) const PAPER: Color = Color::from_rgb(238, 220, 184);
pub(super) const PEN: Color = Color::from_rgb(58, 34, 32);
/// Titles, buttons and places. A narrow face, so it runs a little larger.
pub(super) fn display(size: f32) -> FontId {
    FontId::new(size * 1.14, FontFamily::Name("title".into()))
}
/// Numbers on the table.
pub(super) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub(super) fn fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let folder = PathBuf::from(env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    let body = FontFamily::Proportional;
    let title = FontFamily::Name("title".into());
    let strong = FontFamily::Name("bold".into());
    let fallback = defs.families[&body].clone();
    for family in [&title, &strong] {
        defs.families.insert(family.clone(), fallback.clone());
    }
    for (key, families) in [
        ("segoeuib", vec![title.clone(), strong]),
        ("segoeui", vec![body]),
    ] {
        if let Ok(bytes) = fs::read(folder.join(format!("{key}.ttf"))) {
            defs.font_data
                .insert(key.into(), Arc::new(egui::FontData::from_owned(bytes)));
            for family in families {
                defs.families
                    .get_mut(&family)
                    .unwrap()
                    .insert(0, key.into());
            }
        }
    }
    defs.font_data.insert(
        "grenze".into(),
        Arc::new(egui::FontData::from_static(TITLE_FONT)),
    );
    defs.families
        .get_mut(&title)
        .unwrap()
        .insert(0, "grenze".into());
    ctx.set_fonts(defs);
}
pub(super) fn brand_icon(ui: &Panel, center: Pos2, size: f32) {
    let key = egui::Id::new("mechabob-logo");
    let logo = ui
        .ctx()
        .data(|data| data.get_temp::<TextureHandle>(key))
        .unwrap_or_else(|| {
            let im = image::load_from_memory(include_bytes!("../assets/mechabob.png"))
                .expect("MechaBob icon")
                .thumbnail(96, 96)
                .to_rgba8();
            let tex = ui.ctx().load_texture(
                "MechaBob",
                egui::ColorImage::from_rgba_unmultiplied([96, 96], &im),
                egui::TextureOptions::LINEAR,
            );
            ui.ctx().data_mut(|data| data.insert_temp(key, tex.clone()));
            tex
        });
    ui.painter().image(
        logo.id(),
        Rect::from_center_size(center, vec2(size, size)),
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color::WHITE,
    );
}
pub(super) fn brand(ui: &mut Panel) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 65.), Sense::hover());
    let p = ui.painter();
    let c = r.left_center() + vec2(21., -2.);
    brand_icon(ui, c, 46.);
    wordmark(p, c + vec2(25., -8.), 121.);
    p.text(
        c + vec2(30., 14.),
        Align2::LEFT_CENTER,
        "Battlegrounds",
        FontId::proportional(12.5),
        MUTED,
    );
}
/// "1st", "2nd", "3rd", "4th" and so on.
pub(super) fn ordinal(n: i32) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}
/// "2026-12-19 21:34:35" as "19 Dec, 21:34".
pub(super) fn when(start: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let part = |a: usize, b: usize| start.get(a..b).and_then(|t| t.parse::<usize>().ok());
    match (part(5, 7), part(8, 10), start.get(11..16)) {
        (Some(m @ 1..=12), Some(d), Some(time)) => format!("{d} {}, {time}", MONTHS[m - 1]),
        _ => start.to_owned(),
    }
}
/// The name of a recorded match, as people would say it.
pub(super) fn match_title(name: &str) -> String {
    let Some((start, rest)) = name.split_once(" · #") else {
        return name.to_owned();
    };
    match rest.split_once(' ') {
        Some((place, hero)) => match place.parse() {
            Ok(n) if n > 0 => format!("{hero}, {}, {}", ordinal(n), when(start)),
            _ => format!("{hero}, {}", when(start)),
        },
        None => name.to_owned(),
    }
}
/// A sheet of paper for something worth remembering.
pub(super) fn paper(ui: &mut Panel, add: impl FnOnce(&mut Panel)) {
    egui::Frame::new()
        .fill(PAPER)
        .stroke(Stroke::new(1.0_f32, Color::from_rgb(188, 150, 104)))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(20, 16))
        .shadow(egui::Shadow {
            offset: [0, 5],
            blur: 14,
            spread: 0,
            color: Color::from_black_alpha(110),
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(PEN);
            let w = &mut ui.visuals_mut().widgets;
            w.inactive.weak_bg_fill = Color::from_rgb(222, 196, 150);
            w.hovered.weak_bg_fill = Color::from_rgb(210, 178, 126);
            w.active.weak_bg_fill = Color::from_rgb(196, 160, 106);
            for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                v.bg_stroke = Stroke::new(1.0_f32, Color::from_rgb(168, 128, 82));
            }
            add(ui);
        });
    ui.add_space(8.);
}
pub(super) fn fit(ui: &Panel, text: &str, font: FontId, width: f32) -> String {
    let mut t = text.to_owned();
    if ui
        .painter()
        .layout_no_wrap(t.clone(), font.clone(), CREAM)
        .size()
        .x
        > width
    {
        while !t.is_empty()
            && ui
                .painter()
                .layout_no_wrap(format!("{t}…"), font.clone(), CREAM)
                .size()
                .x
                > width
        {
            t.pop();
        }
        t.push('…');
    }
    t
}
/// Where the bar counter stands on the first page.
pub(super) fn horizon(screen: Rect) -> f32 {
    (screen.width() * 0.345).clamp(336., 470.)
}
/// The painting behind the first page: the tavern at dusk, or the wall behind
/// its bar. It moves with the page. The counter starts beside the menu.
pub(super) fn backdrop(ctx: &egui::Context, up: f32, inside: bool, menu: f32) {
    let screen = ctx.screen_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    p.rect_filled(screen, 0., INK);
    let bar = horizon(screen) - up;
    if bar < 0. {
        return;
    }
    let t = if inside {
        texture(ctx, "inside", include_bytes!("../assets/inside.jpg"), false)
    } else {
        texture(ctx, "tavern", include_bytes!("../assets/tavern.jpg"), false)
    };
    let r = Rect::from_min_max(pos2(0., bar - horizon(screen)), pos2(screen.right(), bar));
    let shape = r.aspect_ratio() / t.aspect_ratio();
    let (w, h) = (shape.min(1.), 1. / shape.max(1.));
    let (x, y) = ((1. - w) * 0.86, (1. - h) * if inside { 0.2 } else { 0.62 });
    p.image(
        t.id(),
        r,
        Rect::from_min_max(pos2(x, y), pos2(x + w, y + h)),
        Color::WHITE,
    );
    let navy = |alpha| Color::from_rgba_unmultiplied(11, 17, 33, alpha);
    // Names of any length stay readable on the dark side.
    let (wide, side) = if inside { (0.84, 255) } else { (0.66, 220) };
    let half = Rect::from_min_max(r.min, pos2(r.left() + r.width() * wide, r.bottom()));
    sweep(&p, half, navy(side), Color::TRANSPARENT);
    let sky = Rect::from_min_size(r.min, vec2(r.width(), 90.));
    fade(&p, sky, navy(150), Color::TRANSPARENT);
    let low = Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * 0.42), r.max);
    fade(&p, low, Color::TRANSPARENT, navy(205));
    let top = Rect::from_min_max(pos2(menu, bar), pos2(r.right(), bar + 22.));
    counter(&p, top);
}
/// The shelf behind the title of a plain page, with the things that belong to it.
/// `busy` is how much of its right side is covered by controls.
pub(super) fn shelf(ctx: &egui::Context, page: usize, menu: f32, narrow: bool, busy: f32) {
    let screen = ctx.screen_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    p.rect_filled(screen, 0., INK);
    let board = shelf_board(narrow);
    // The empty shelf repeats along the page.
    let t = texture(ctx, "shelf", include_bytes!("../assets/shelf.jpg"), true);
    let wall = Rect::from_min_max(pos2(menu, 0.), pos2(screen.right(), board));
    let times = wall.width() / (board * t.aspect_ratio());
    let part = Rect::from_min_max(pos2(0., 0.), pos2(times, 1.));
    p.image(t.id(), wall, part, Color::WHITE);
    let t = texture(
        ctx,
        "shelves",
        include_bytes!("../assets/shelves.jpg"),
        false,
    );
    let n = SHELVES.len() as f32;
    let wide = board * t.aspect_ratio() * n;
    let left = screen.right() - busy - wide;
    if left > menu + 110. {
        let row = SHELVES.iter().position(|p| *p == page).unwrap_or(11) as f32;
        // A little inside its row, so that no neighbour shines through.
        let e = 3. / t.size_vec2().y;
        let mut m = egui::Mesh::with_texture(t.id());
        // Both ends melt into the empty shelf.
        for (x, alpha) in [(0., 0.), (0.09, 1.), (0.91, 1.), (1., 0.)] {
            for (y, v) in [(0., row / n + e), (board, (row + 1.) / n - e)] {
                m.vertices.push(egui::epaint::Vertex {
                    pos: pos2(left + wide * x, y),
                    uv: pos2(x, v),
                    color: Color::WHITE.gamma_multiply(alpha),
                });
            }
        }
        for i in [0, 2, 4] {
            m.add_triangle(i, i + 1, i + 2);
            m.add_triangle(i + 1, i + 2, i + 3);
        }
        p.add(egui::Shape::mesh(m));
    }
    let edge = if narrow { 8. } else { 12. };
    counter(
        &p,
        Rect::from_min_size(pos2(menu, board), vec2(screen.right() - menu, edge)),
    );
}
/// How far down the shelf behind the title lies.
pub(super) fn shelf_board(narrow: bool) -> f32 {
    if narrow { 56. } else { 76. }
}
/// The painted shelves from top to bottom, by page. The last one is for a live game.
const SHELVES: [usize; 12] = [
    REPLAY, FLAGS, DRILLS, TABLE, SIMULATOR, CARDS, BUILDS, NOTES, OVERLAY, LINK, DATA, LIVE,
];
/// Some night behind MechaBob, so that he stands out from the copper around him.
fn shade(p: &egui::Painter, foot: Pos2, high: f32) {
    let c = foot - vec2(0., high * 0.5);
    let around = p.with_clip_rect(Rect::from_min_max(
        pos2(0., 0.),
        pos2(f32::INFINITY, foot.y),
    ));
    glow(
        &around,
        c,
        vec2(0.86, 0.8) * high,
        Color::from_rgba_unmultiplied(9, 14, 28, 235),
    );
}
/// Text on the painting, down to the bar. Returns the button that was pressed.
pub(super) fn scene(
    ui: &mut Panel,
    scroll: f32,
    mood: Mood,
    title: &str,
    text: &str,
    buttons: &[&str],
) -> Option<usize> {
    let start = ui.next_widget_position();
    let bar = horizon(ui.ctx().screen_rect()) - scroll;
    let area = Rect::from_min_max(start, pos2(start.x + ui.available_width(), bar + 22.));
    let font = display((area.width() / 20.).clamp(36., 52.));
    let p = ui.painter();
    let high = ((bar - start.y) * 0.62).clamp(120., 230.);
    if area.width() > 640. {
        let foot = pos2(area.right() - high * BROAD * 0.5 - 6., bar + 1.);
        shade(p, foot, high);
        bob(p, mood, foot, high);
    }
    let g = p.layout_no_wrap(title.into(), font, CREAM);
    let text = p.layout(
        text.into(),
        FontId::proportional(17.),
        CREAM,
        (area.width() * 0.6).min(460.),
    );
    let high = g.size().y + text.size().y + if buttons.is_empty() { 0. } else { 60. };
    let mut at = pos2(start.x, start.y.midpoint(bar) - high / 2.);
    let below = g.size().y;
    p.galley(at, g, CREAM);
    at.y += below;
    let below = text.size().y;
    p.galley(at + vec2(1., 0.), text, CREAM);
    at.y += below + 20.;
    let mut picked = None;
    for (i, name) in buttons.iter().enumerate() {
        let r = Rect::from_min_size(at, vec2(170., 38.));
        let hit = if i == 0 {
            ui.put(r, primary(name))
        } else {
            let label = Text::new(*name).font(display(17.)).color(CREAM);
            let plain = egui::Button::new(label)
                .fill(Color::from_rgba_unmultiplied(30, 42, 66, 238))
                .stroke(Stroke::new(1.0_f32, COPPER));
            ui.put(r, plain)
        };
        if hit.clicked() {
            picked = Some(i);
        }
        at.x += 180.;
    }
    ui.advance_cursor_after_rect(area);
    ui.add_space(20.);
    picked
}
/// Recent places in one mode, oldest on the left.
fn trend(ui: &mut Panel, mode: &str, games: &[&Finish]) {
    let duos = mode == "duos";
    let wins = games.iter().filter(|g| g.place == 1).count();
    let top = games
        .iter()
        .filter(|g| g.place <= if duos { 2 } else { 4 })
        .count();
    let n = games.len() as f32;
    let avg = games.iter().map(|g| g.place).sum::<i32>() as f32 / n;
    ui.horizontal(|ui| {
        heading(ui, if duos { "Duos form" } else { "Solo form" });
        ui.label(
            Text::new(match games.len() {
                1 => "Last game".into(),
                n => format!("Last {n} games"),
            })
            .size(14.5)
            .color(MUTED),
        );
    });
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
    let p = ui.painter();
    let worst = if duos { 4 } else { 8 };
    let chart = Rect::from_min_max(r.min + vec2(34., 12.), r.max - vec2(4., 12.));
    let y = |place: i32| {
        chart.top() + chart.height() * ((place - 1) as f32 / (worst - 1) as f32).clamp(0., 1.)
    };
    for place in [1, if duos { 2 } else { 4 }, worst] {
        p.line_segment(
            [pos2(chart.left(), y(place)), pos2(chart.right(), y(place))],
            Stroke::new(1.0_f32, EDGE_LINE),
        );
        p.text(
            pos2(chart.left() - 8., y(place)),
            Align2::RIGHT_CENTER,
            ordinal(place),
            display(13.5),
            MUTED,
        );
    }
    let gap = chart.width() / n;
    let at = |i: usize, g: &Finish| pos2(chart.left() + (i as f32 + 0.5) * gap, y(g.place));
    let line = games.iter().rev().enumerate().collect::<Vec<_>>();
    for pair in line.windows(2) {
        p.line_segment(
            [at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1)],
            Stroke::new(2.0_f32, MUTED.gamma_multiply(0.6)),
        );
    }
    for (i, g) in line {
        let c = at(i, g);
        let hit = ui.interact(
            Rect::from_center_size(pos2(c.x, r.center().y), vec2(gap, r.height())),
            ui.id().with((mode, i)),
            Sense::hover(),
        );
        let grow = if hit.hovered() { 2. } else { 0. };
        p.circle_filled(c, 8. + grow, INK);
        p.circle_filled(c, 5.5 + grow, if g.place == 1 { AQUA } else { CREAM });
        hit.on_hover_text(format!(
            "{}   {}\n{}, turn {}",
            ordinal(g.place),
            g.hero,
            when(&g.start),
            g.turn
        ));
    }
    metrics(
        ui,
        &[
            ("Average place", format!("{avg:.2}")),
            ("First places", wins.to_string()),
            (
                if duos { "Top 2" } else { "Top 4" },
                format!("{:.0}%", top as f32 / n * 100.),
            ),
        ],
    );
    ui.add_space(14.);
}
/// What to do before the first game, with finished steps ticked.
fn checklist(ui: &mut Panel, steps: &[(bool, &str, &str)]) {
    box_ui(ui, |ui| {
        heading(ui, "Get started");
        for (i, (done, name, detail)) in steps.iter().enumerate() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(30., 40.), Sense::hover());
                let p = ui.painter();
                let c = r.center();
                p.circle_filled(c, 13., if *done { AQUA } else { LIFT });
                if *done {
                    for (a, b) in [((-5., 0.), (-1.5, 4.)), ((-1.5, 4.), (5., -4.))] {
                        p.line_segment(
                            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
                            Stroke::new(2.2_f32, INK),
                        );
                    }
                } else {
                    p.text(c, Align2::CENTER_CENTER, i + 1, display(14.), CREAM);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.label(Text::new(*name).size(16.).color(CREAM));
                    ui.label(Text::new(*detail).size(14.).color(MUTED));
                });
            });
        }
    });
}
impl Desk {
    pub(super) fn home(&mut self, ui: &mut Panel) {
        let Some(g) = self.games.first().cloned() else {
            self.welcome(ui);
            return;
        };
        let mut open = None;
        let latest = self
            .records
            .iter()
            .position(|(name, _)| *name == progress::record_name(&g));
        let start = ui.next_widget_position();
        let bar = horizon(ui.ctx().screen_rect()) - self.scroll;
        let area = Rect::from_min_max(start, pos2(start.x + ui.available_width(), bar + 22.));
        let p = ui.painter();
        let big = display((area.width() / 20.).clamp(36., 54.));
        let title = p.text(
            start + vec2(0., 2.),
            Align2::LEFT_TOP,
            format!("You finished {}", ordinal(g.place)),
            big,
            CREAM,
        );
        let room = area.width() * 0.66;
        let font = display(25.);
        let hero = p.text(
            title.left_bottom() + vec2(1., -14.),
            Align2::LEFT_TOP,
            fit(ui, &g.hero, font.clone(), room),
            font,
            HONEY,
        );
        if let Some(d) = self
            .cat
            .cards
            .values()
            .find(|d| d.name == g.hero && d.card_type == "HERO")
        {
            inspect(
                &ui.interact(hero, ui.id().with("latest hero"), Sense::hover()),
                &d.card_id,
            );
        }
        let mut line = format!(
            "{}, {} turns",
            if g.mode == "duos" { "Duos" } else { "Solo" },
            g.turn
        );
        if !g.build.is_empty() {
            line += &format!(", {}", g.build);
        }
        let font = FontId::proportional(16.5);
        let facts = p.text(
            hero.left_bottom() + vec2(0., 1.),
            Align2::LEFT_TOP,
            fit(ui, &line, font.clone(), room),
            font,
            CREAM,
        );
        let button = Rect::from_min_size(facts.left_bottom() + vec2(0., 12.), vec2(168., 38.));
        if let Some(i) = latest
            && ui.put(button, primary("Review this match")).clicked()
        {
            open = Some(i);
        }
        // He heard how it went.
        let stage = (area.width() - 830.).min(250.) / BROAD;
        if stage > 90. {
            let high = stage.min((bar - start.y) * 0.62);
            let foot = pos2(area.right() - high * BROAD * 0.5 - 4., bar + 1.);
            let mood = Mood::finish(g.place, g.mode == "duos");
            shade(ui.painter(), foot, high);
            bob(ui.painter(), mood, foot, high);
        }
        // The board that finished the game stands on the counter.
        if let Some(board) = latest.and_then(|i| insights::final_board(&self.records[i].1)) {
            let high = (bar - button.bottom() - 14.).clamp(60., 146.);
            let w = (high * 0.80).min((area.width() - 6.) / 7.);
            for (i, c) in board.iter().take(7).enumerate() {
                let r = Rect::from_min_max(
                    pos2(area.left() + i as f32 * w, bar - high + 5.),
                    pos2(area.left() + (i + 1) as f32 * w, bar + 5.),
                );
                let res = ui.interact(r, ui.id().with(("final", i)), Sense::hover());
                let look = Look {
                    hot: res.hovered(),
                    ..Default::default()
                };
                self.art.stand(ui, c, r.shrink2(vec2(3., 0.)), look);
                inspect(&res, &c.card_id);
            }
        }
        ui.advance_cursor_after_rect(area);
        ui.add_space(20.);
        self.notices(ui);
        let total = ui.available_width();
        let gap = 40.;
        let wide = total > 760.;
        let first = if wide { (total - gap) * 0.60 } else { total };
        let second = if wide { total - gap - first } else { total };
        let mut left = |desk: &mut Self, ui: &mut Panel| {
            desk.lesson(ui);
            desk.flags_hint(ui);
            if desk.records.is_empty() {
                return;
            }
            ui.add_space(10.);
            heading(ui, "Recent matches");
            ui.spacing_mut().item_spacing.y = 0.;
            for i in 0..desk.records.len().min(if wide { 12 } else { 6 }) {
                if desk.match_row(ui, i) {
                    open = Some(i);
                }
            }
        };
        let right = |desk: &mut Self, ui: &mut Panel| {
            for mode in ["duos", "solo"] {
                let games = desk
                    .games
                    .iter()
                    .filter(|g| g.mode == mode)
                    .collect::<Vec<_>>();
                if !games.is_empty() {
                    trend(ui, mode, &games);
                }
            }
            desk.session(ui);
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (width, column) in [first, second].into_iter().zip([0, 1]) {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.;
                        ui.set_width(width);
                        if column == 0 {
                            left(self, ui);
                        } else {
                            right(self, ui);
                        }
                    });
                }
            });
        } else {
            left(self, ui);
            ui.add_space(16.);
            right(self, ui);
        }
        if let Some(i) = open {
            self.open_step(i, 0);
        }
    }
    /// One finished match on one line: place, hero, last board and date.
    fn match_row(&mut self, ui: &mut Panel, i: usize) -> bool {
        let (name, tape) = &self.records[i];
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 66.), Sense::click());
        let p = ui.painter();
        let hover = ui.ctx().animate_bool(res.id, res.hovered());
        p.rect_filled(r, 8., SURFACE.gamma_multiply(hover));
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(1.0_f32, EDGE_LINE.gamma_multiply(0.7)),
        );
        let game = (self.games.iter()).find(|g| progress::record_name(g) == *name);
        let (date, summary) = name.split_once(" · ").unwrap_or(("", name));
        let (place, hero) = summary.split_once(' ').unwrap_or(("", summary));
        let place = place.trim_start_matches('#').parse().unwrap_or(0);
        p.text(
            pos2(r.left() + 6., r.center().y),
            Align2::LEFT_CENTER,
            ordinal(place),
            display(27.),
            if place == 1 { AQUA } else { CREAM },
        );
        let id = tape
            .steps
            .iter()
            .rev()
            .find_map(|s| s.state.hero_card_id.as_deref().filter(|id| !id.is_empty()));
        if let Some(id) = id {
            let c = pos2(r.left() + 84., r.center().y);
            self.art.medal(ui, id, c, vec2(23., 26.), false);
        }
        let size = (r.width() * 0.062).clamp(30., 46.);
        let boards = 7. * size + 4.;
        let text = r.left() + 118.;
        let room = r.right() - boards - 14. - text;
        let font = FontId::proportional(17.);
        let p = ui.painter();
        let hero_rect = p.text(
            pos2(text, r.center().y - 11.),
            Align2::LEFT_CENTER,
            fit(ui, hero, font.clone(), room),
            font,
            CREAM,
        );
        if let Some(id) = id {
            inspect(
                &ui.interact(hero_rect, res.id.with("hero"), Sense::hover()),
                id,
            );
        }
        let day = when(date);
        let day = day.split(',').next().unwrap_or_default();
        let facts = match game {
            Some(g) if !g.build.is_empty() => format!("{}, {day}", g.build),
            _ => day.to_owned(),
        };
        let font = FontId::proportional(14.);
        p.text(
            pos2(text, r.center().y + 12.),
            Align2::LEFT_CENTER,
            fit(ui, &facts, font.clone(), room),
            font,
            MUTED,
        );
        if let Some(b) = insights::final_board(tape) {
            let at = pos2(r.right() - boards, r.center().y - size * 0.54 - 1.);
            self.art.lineup(ui, b, at, size, res.id);
        }
        res.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }
    fn welcome(&mut self, ui: &mut Panel) {
        scene(
            ui,
            self.scroll,
            Mood::Ready,
            "Welcome to MechaBob",
            "Advice beside the game, and a replay of every decision after it.",
            &[],
        );
        self.notices(ui);
        checklist(
            ui,
            &[
                (
                    self.progress.logging == Some(true),
                    "Turn on Hearthstone logging",
                    "MechaBob reads the game's own log and never touches the game.",
                ),
                (
                    tray::status() != "Tracker off",
                    "Start the tracker",
                    "It waits in the taskbar corner and wakes with Hearthstone.",
                ),
                (
                    false,
                    "Play a game of Battlegrounds",
                    "The replay appears here when it ends.",
                ),
            ],
        );
        ui.horizontal(|ui| {
            if ui.button("Import earlier games").clicked() {
                self.job("import");
            }
            if ui.button("Browse cards").clicked() {
                self.page = CARDS;
            }
        });
    }
}

impl Art {
    /// Printed cards side by side. The chosen one glows.
    pub(super) fn gallery(
        &mut self,
        ui: &mut Panel,
        cards: &[&mechabob::model::Def],
        selected: &mut usize,
        filter: impl std::hash::Hash,
    ) {
        let gap = 12.;
        let room = ui.available_width() - 14.;
        let cols = ((room + gap) / 138.).floor().clamp(2., 8.) as usize;
        let w = ((room + gap) / cols as f32 - gap).floor();
        let h = (w * PRINTED).round();
        egui::ScrollArea::vertical()
            .id_salt(filter)
            .auto_shrink([false, false])
            .show_rows(ui, h + gap, cards.len().div_ceil(cols), |ui, range| {
                ui.spacing_mut().item_spacing = vec2(gap, 0.);
                for row in range {
                    ui.horizontal_top(|ui| {
                        for (i, d) in cards.iter().enumerate().skip(row * cols).take(cols) {
                            let (r, res) = ui.allocate_exact_size(vec2(w, h + gap), Sense::click());
                            let r = Rect::from_min_size(r.min + vec2(0., 5.), vec2(w, h));
                            let active = i == *selected;
                            let hover = ui.ctx().animate_bool(res.id, res.hovered());
                            self.exhibit(ui, d, r, active, hover);
                            inspect(&res, &d.card_id);
                            if res
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                *selected = i;
                            }
                        }
                    });
                }
            });
    }
    fn exhibit(&mut self, ui: &Panel, d: &mechabob::model::Def, r: Rect, active: bool, hover: f32) {
        let p = ui.painter();
        if active || hover > 0. {
            let light = Color::from_rgba_unmultiplied(246, 178, 84, 150);
            let how = if active { 1. } else { hover * 0.5 };
            glow(p, r.center(), r.size() * 0.64, light.gamma_multiply(how));
        }
        let r = r.expand(2.5 * hover);
        let hero = d.card_type == "HERO";
        if hero {
            let w = r.width() * 0.84;
            let window = Rect::from_center_size(
                r.center() - vec2(0., 16.),
                vec2(w, (w * 1.22).min(r.height() - 50.)),
            );
            let look = Look {
                hot: active,
                ..Default::default()
            };
            self.frame(ui, &d.card_id, window, true, look);
        } else if self.printed(ui, &d.card_id, r) {
            return;
        } else {
            p.rect_filled(r.shrink(4.), 9., SURFACE);
            let info = if d.card_type == "MINION" {
                format!("Tier {}\n{} / {}", d.tier, d.attack, d.health)
            } else {
                format!("Tier {}\n{} gold", d.tier, d.cost)
            };
            p.text(
                r.center() - vec2(0., 14.),
                Align2::CENTER_CENTER,
                info,
                FontId::proportional(15.),
                MUTED,
            );
        }
        // Heroes and cards without a picture need their name.
        let mut job = egui::text::LayoutJob::simple(
            d.name.clone(),
            FontId::proportional(14.5),
            CREAM,
            r.width() - 8.,
        );
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        let text = ui.fonts(|f| f.layout_job(job));
        p.galley(
            pos2(r.center().x, r.bottom() - 21. - text.size().y / 2.),
            text,
            CREAM,
        );
    }
}
