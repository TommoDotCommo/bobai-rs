//! Shared artwork, type and interactive match history for the desktop client.
use super::*;
use egui::{
    Align2, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2,
};
pub(super) const CREAM: Color = Color::from_rgb(255, 242, 215);
pub(super) const EDGE_LINE: Color = Color::from_rgb(60, 53, 82);
pub(super) const SIDE: Color = Color::from_rgb(25, 22, 42);
pub(super) fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
pub(super) fn fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let folder = PathBuf::from(env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    let body = FontFamily::Proportional;
    let title = FontFamily::Name("title".into());
    defs.families
        .insert(title.clone(), defs.families[&body].clone());
    for (key, family) in [("georgiab", title), ("segoeui", body)] {
        if let Ok(bytes) = fs::read(folder.join(format!("{key}.ttf"))) {
            defs.font_data
                .insert(key.into(), Arc::new(egui::FontData::from_owned(bytes)));
            defs.families
                .get_mut(&family)
                .unwrap()
                .insert(0, key.into());
        }
    }
    ctx.set_fonts(defs);
}
pub(super) fn star(p: &egui::Painter, c: Pos2, r: f32, color: Color) {
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let ray = egui::Vec2::angled(a);
        let normal = ray.rot90() * r * 0.17;
        let tip = c + ray * r * if i % 2 == 0 { 1. } else { 0.67 };
        p.add(egui::Shape::convex_polygon(
            vec![c + normal, tip, c - normal],
            color,
            Stroke::NONE,
        ));
    }
}
pub(super) fn brand_icon(ui: &Panel, center: Pos2, size: f32) {
    let key = egui::Id::new("bobai-logo");
    let logo = ui
        .ctx()
        .data(|data| data.get_temp::<TextureHandle>(key))
        .unwrap_or_else(|| {
            let im = image::load_from_memory(include_bytes!("../assets/bobai.png"))
                .expect("BobAI icon")
                .thumbnail(96, 96)
                .to_rgba8();
            let tex = ui.ctx().load_texture(
                "BobAI",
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
    let c = r.left_center() + vec2(24., -2.);
    brand_icon(ui, c, 48.);
    p.text(
        c + vec2(32., -8.),
        Align2::LEFT_CENTER,
        "BobAI",
        display(25.),
        CREAM,
    );
    p.text(
        c + vec2(33., 14.),
        Align2::LEFT_CENTER,
        "BATTLEGROUNDS",
        FontId::proportional(10.5),
        HONEY,
    );
}
pub(super) fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(Text::new(label).size(16.).color(INK).strong())
        .fill(HONEY)
        .stroke(Stroke::new(1.0_f32, CREAM))
        .corner_radius(8.)
        .min_size(vec2(145., 37.))
}
fn fit(ui: &Panel, text: &str, font: FontId, width: f32) -> String {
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
#[derive(Default)]
pub(super) struct Landscape {
    inn: Option<TextureHandle>,
    chapters: Option<TextureHandle>,
}
impl Landscape {
    fn banner(&mut self, ui: &mut Panel, chapter: usize, height: f32) -> Rect {
        let (slot, bytes, name) = if chapter == 0 {
            (
                &mut self.inn,
                include_bytes!("../assets/tavern.png").as_slice(),
                "tavern",
            )
        } else {
            (
                &mut self.chapters,
                include_bytes!("../assets/chapters.png").as_slice(),
                "chapters",
            )
        };
        let t = slot.get_or_insert_with(|| {
            let im = image::load_from_memory(bytes)
                .expect("embedded illustration")
                .into_rgba8();
            ui.ctx().load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied(
                    [im.width() as usize, im.height() as usize],
                    &im,
                ),
                Default::default(),
            )
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let (top, bottom) = match chapter {
            1 => (0.002, 0.329),
            2 => (0.335, 0.661),
            3 => (0.669, 0.998),
            _ => (0., 1.),
        };
        let aspect = r.aspect_ratio() / (t.aspect_ratio() / (bottom - top));
        let h = (bottom - top) / aspect.max(1.);
        let y = (top + bottom - h) * 0.5;
        let w = aspect.min(1.);
        let x = (1. - w) * 0.69;
        egui::Image::new(&*t)
            .uv(Rect::from_min_max(pos2(x, y), pos2(x + w, y + h)))
            .corner_radius(15)
            .paint_at(ui, r);
        let p = ui.painter();
        // Fade the artwork behind variable-length names at narrow widths.
        let mut fade = egui::Mesh::default();
        for (x, alpha) in [(0., 155), (0.30, 130), (0.63, 0)] {
            for y in [r.top() + 1., r.bottom() - 1.] {
                fade.colored_vertex(
                    pos2(r.left() + x * r.width(), y),
                    Color::from_rgba_unmultiplied(15, 10, 31, alpha),
                );
            }
        }
        for i in [0, 2] {
            fade.add_triangle(i, i + 1, i + 2);
            fade.add_triangle(i + 1, i + 2, i + 3);
        }
        p.add(egui::Shape::mesh(fade));
        p.rect_stroke(
            r,
            15.,
            Stroke::new(1.0_f32, Color::from_rgb(100, 74, 104)),
            StrokeKind::Inside,
        );
        r
    }
    pub(super) fn chapter(&mut self, ui: &mut Panel, page: usize) {
        let (n, caption, title) = match page {
            1 => (0, "AT THE TABLE", "Live game"),
            2 => (1, "MATCH HISTORY", "Replay"),
            3 => (2, "COLLECTION", "Card library"),
            4 => (3, "STRATEGY", "Build guides"),
            5 => (0, "CUSTOMISE", "Overlay"),
            6 => (1, "LOCAL HISTORY", "Data & learning"),
            _ => (3, "SIMULATION", "Validation"),
        };
        let r = self.banner(ui, n, (ui.available_width() / 8.4).clamp(86., 135.));
        let p = ui.painter();
        let base = r.left_center() + vec2(24., 0.);
        p.text(
            base - vec2(0., 19.),
            Align2::LEFT_CENTER,
            caption,
            FontId::proportional(13.),
            HONEY,
        );
        p.text(
            base + vec2(0., 10.),
            Align2::LEFT_CENTER,
            title,
            display(29.),
            CREAM,
        );
        ui.add_space(8.);
    }
}
fn trend(ui: &mut Panel, mode: &str, games: &[&Finish]) {
    let wins = games.iter().filter(|g| g.place == 1).count();
    let n = games.len() as f32;
    let avg = games.iter().map(|g| g.place).sum::<i32>() as f32 / n;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 13., SURFACE);
    p.rect_stroke(r, 13., Stroke::new(1.0_f32, EDGE_LINE), StrokeKind::Inside);
    let origin = r.min + vec2(19., 19.);
    p.text(
        origin,
        Align2::LEFT_CENTER,
        format!(
            "{}     /     LAST {} GAMES",
            mode.to_uppercase(),
            games.len()
        ),
        FontId::proportional(13.),
        LILAC,
    );
    let width = (r.width() * 0.145).min(148.);
    for (i, (k, v, col)) in [
        ("Avg. place", format!("{avg:.2}"), CREAM),
        ("Wins", wins.to_string(), HONEY),
        ("Win rate", format!("{:.0}%", wins as f32 / n * 100.), AQUA),
    ]
    .into_iter()
    .enumerate()
    {
        let c = origin + vec2(i as f32 * width, 36.);
        p.text(c, Align2::LEFT_CENTER, v, display(24.), col);
        p.text(
            c + vec2(0., 30.),
            Align2::LEFT_CENTER,
            k,
            FontId::proportional(14.),
            MUTED,
        );
    }
    let chart = Rect::from_min_max(
        pos2(origin.x + width * 3.1, r.top() + 34.),
        r.max - vec2(26., 22.),
    );
    p.text(
        chart.left_top() - vec2(0., 15.),
        Align2::LEFT_CENTER,
        "PLACEMENT",
        FontId::proportional(12.),
        MUTED,
    );
    p.text(
        chart.right_top() - vec2(0., 15.),
        Align2::RIGHT_CENTER,
        "Latest",
        FontId::proportional(12.),
        MUTED,
    );
    for j in 0..=2 {
        let y = chart.top() + j as f32 * chart.height() / 2.;
        p.line_segment(
            [pos2(chart.left(), y), pos2(chart.right(), y)],
            Stroke::new(1.0_f32, EDGE_LINE),
        );
    }
    let mut last = None;
    let step = chart.width() / n;
    for (i, g) in games.iter().rev().enumerate() {
        let at = pos2(
            chart.left() + (i as f32 + 0.5) * step,
            chart.top()
                + 8.
                + (chart.height() - 14.)
                    * ((g.place - 1) as f32 / if mode == "duos" { 3. } else { 7. }).clamp(0., 1.),
        );
        if let Some(prev) = last {
            p.line_segment([prev, at], Stroke::new(2.0_f32, LILAC));
        }
        last = Some(at);
        let hit = ui.interact(
            Rect::from_center_size(pos2(at.x, chart.center().y), vec2(step, chart.height())),
            ui.id().with((mode, i)),
            Sense::hover(),
        );
        let col = if g.place == 1 { HONEY } else { LILAC };
        p.circle_filled(at, if hit.hovered() { 7. } else { 5. }, col);
        if step > 28. {
            p.text(
                at + vec2(0., if g.place == 1 { 14. } else { -14. }),
                Align2::CENTER_CENTER,
                format!("#{}", g.place),
                FontId::proportional(13.),
                CREAM,
            );
        }
        hit.on_hover_text(format!(
            "#{}   {}\n{}   ·   Turn {}",
            g.place, g.hero, g.start, g.turn
        ));
    }
}
impl Desk {
    pub(super) fn home(&mut self, ui: &mut Panel) {
        let r = self
            .landscape
            .banner(ui, 0, (ui.available_width() * 0.263).clamp(206., 310.));
        let base = r.left_center() + vec2(26., 0.);
        let mut open = None;
        let g = self.games.first();
        let title = g.map_or("The Tavern", |g| g.hero.as_str());
        let label = g.map_or("WELCOME TO BOBAI".into(), |g| {
            format!(
                "LATEST MATCH     /     {}     /     #{}",
                g.mode.to_uppercase(),
                g.place
            )
        });
        let p = ui.painter();
        star(p, base - vec2(-8., 68.), 8., HONEY);
        p.text(
            base + vec2(24., -68.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.),
            HONEY,
        );
        let font = display((r.width() / 25.).clamp(23., 37.));
        let area = p.text(
            base - vec2(0., 27.),
            Align2::LEFT_CENTER,
            fit(ui, title, font.clone(), r.width() * 0.56),
            font,
            CREAM,
        );
        if let Some(g) = g {
            if let Some(d) = self
                .cat
                .cards
                .values()
                .find(|d| d.name == g.hero && d.card_type == "HERO")
            {
                inspect(
                    &ui.interact(area, ui.id().with("latest hero"), Sense::hover()),
                    &d.card_id,
                );
            }
            let line = format!(
                "Turn {}    ·    {}",
                g.turn,
                if g.build.is_empty() {
                    "Build unknown"
                } else {
                    &g.build
                }
            );
            p.text(
                base + vec2(0., 9.),
                Align2::LEFT_CENTER,
                fit(ui, &line, FontId::proportional(16.), r.width() * 0.55),
                FontId::proportional(16.),
                CREAM,
            );
        }
        let most_recent = g.and_then(|g| {
            self.records
                .iter()
                .position(|(name, _)| *name == format!("{} · #{} {}", g.start, g.place, g.hero))
        });
        let button = Rect::from_min_size(base + vec2(0., 39.), vec2(154., 39.));
        if ui
            .put(
                button,
                primary(if most_recent.is_some() {
                    "Review match"
                } else {
                    "Explore cards"
                }),
            )
            .clicked()
        {
            if let Some(i) = most_recent {
                open = Some(i);
            } else {
                self.page = 3;
            }
        }
        ui.advance_cursor_after_rect(r);
        ui.add_space(6.);
        for mode in ["duos", "solo"] {
            let games = self
                .games
                .iter()
                .filter(|g| g.mode == mode)
                .collect::<Vec<_>>();
            if !games.is_empty() {
                trend(ui, mode, &games);
            }
        }
        if !self.records.is_empty() {
            ui.add_space(8.);
            ui.horizontal(|ui| {
                heading(ui, "Recent matches");
                if ui.available_width() > 530. {
                    ui.label(
                        Text::new("Hover a card to inspect it")
                            .size(14.)
                            .color(MUTED),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("All replays").clicked() {
                        self.page = 2;
                    }
                });
            });
            let cols = ((ui.available_width() + 10.) / 282.).floor().clamp(2., 4.) as usize;
            let width = ((ui.available_width() + 10.) / cols as f32 - 10.).floor();
            let total = self.records.len().min(12);
            for start in (0..total).step_by(cols) {
                ui.horizontal_top(|ui| {
                    for i in start..(start + cols).min(total) {
                        let (name, tape) = &self.records[i];
                        let (r, res) = ui.allocate_exact_size(vec2(width, 146.), Sense::click());
                        let p = ui.painter();
                        let hover = ui.ctx().animate_bool(res.id, res.hovered());
                        p.rect_filled(
                            r,
                            12.,
                            SURFACE.lerp_to_gamma(Color::from_rgb(61, 47, 85), hover),
                        );
                        p.rect_stroke(
                            r,
                            12.,
                            Stroke::new(1.0_f32, EDGE_LINE.lerp_to_gamma(HONEY, hover)),
                            StrokeKind::Inside,
                        );
                        let (date, summary) = name.split_once(" · ").unwrap_or(("", name));
                        let (place, hero) = summary.split_once(' ').unwrap_or(("", summary));
                        let c = r.min + vec2(14., 18.);
                        let col = if place == "#1" { HONEY } else { LILAC };
                        p.text(c, Align2::LEFT_CENTER, place, display(18.), col);
                        p.text(
                            r.right_top() + vec2(-13., 18.),
                            Align2::RIGHT_CENTER,
                            date,
                            FontId::proportional(13.),
                            MUTED,
                        );
                        let id = tape.steps.iter().rev().find_map(|s| {
                            s.state.hero_card_id.as_deref().filter(|id| !id.is_empty())
                        });
                        let picture = id.is_some_and(|id| {
                            self.art.thumbnail(
                                ui,
                                id,
                                Rect::from_min_size(c + vec2(0., 20.), vec2(45., 52.)),
                            )
                        });
                        let at = c + vec2(if picture { 55. } else { 0. }, 35.);
                        let font = FontId::proportional(17.);
                        let hero_rect = p.text(
                            at,
                            Align2::LEFT_CENTER,
                            fit(
                                ui,
                                hero,
                                font.clone(),
                                width - if picture { 84. } else { 28. },
                            ),
                            font,
                            CREAM,
                        );
                        if let Some(id) = id {
                            inspect(
                                &ui.interact(hero_rect, res.id.with("hero"), Sense::hover()),
                                id,
                            );
                        }
                        p.text(
                            at + vec2(0., 22.),
                            Align2::LEFT_CENTER,
                            format!(
                                "{} fights   ·   {} decisions",
                                tape.fights.len(),
                                tape.steps.len()
                            ),
                            FontId::proportional(13.),
                            MUTED,
                        );
                        if let Some(s) = tape.steps.iter().rev().find(|s| !s.state.board.is_empty())
                        {
                            let size = ((width - 28. - 6. * 4.) / 7.).min(35.);
                            for (slot, unit) in s.state.board.iter().take(7).enumerate() {
                                let tile = Rect::from_min_size(
                                    c + vec2(slot as f32 * (size + 4.), 83.),
                                    vec2(size, size),
                                );
                                if !self.art.thumbnail(ui, &unit.card_id, tile) {
                                    p.text(
                                        tile.center(),
                                        Align2::CENTER_CENTER,
                                        unit.name
                                            .split_whitespace()
                                            .take(2)
                                            .filter_map(|part| part.chars().next())
                                            .collect::<String>(),
                                        FontId::proportional(13.),
                                        MUTED,
                                    );
                                }
                                inspect(
                                    &ui.interact(tile, res.id.with(slot), Sense::hover()),
                                    &unit.card_id,
                                );
                                if unit.golden {
                                    p.rect_stroke(
                                        tile,
                                        6.,
                                        Stroke::new(1.5_f32, HONEY),
                                        StrokeKind::Inside,
                                    );
                                }
                            }
                        }
                        if res
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            open = Some(i);
                        }
                    }
                });
            }
        }
        if let Some(i) = open {
            self.game = i;
            self.step = 0;
            self.page = 2;
        }
    }
}

impl Art {
    pub(super) fn gallery(
        &mut self,
        ui: &mut Panel,
        cards: &[&bobai::model::Def],
        selected: &mut usize,
        filter: impl std::hash::Hash,
    ) {
        let cols = (ui.available_width() / 114.).floor().clamp(2., 6.) as usize;
        let gap = 8.;
        let w = ((ui.available_width() - 12. + gap) / cols as f32 - gap).floor();
        let h = 198.;
        egui::ScrollArea::vertical()
            .id_salt(filter)
            .max_height(520.)
            .show_rows(ui, h, cards.len().div_ceil(cols), |ui, range| {
                for row in range {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (i, d) in cards.iter().enumerate().skip(row * cols).take(cols) {
                            let (r, res) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            let p = ui.painter_at(r);
                            let active = i == *selected;
                            let accent = if active {
                                HONEY
                            } else if res.hovered() {
                                LILAC
                            } else {
                                EDGE_LINE
                            };
                            p.rect_filled(
                                r,
                                10.,
                                if active {
                                    Color::from_rgb(61, 46, 64)
                                } else {
                                    SURFACE
                                },
                            );
                            p.rect_stroke(
                                r,
                                10.,
                                Stroke::new(if active { 2.0_f32 } else { 1.0_f32 }, accent),
                                StrokeKind::Inside,
                            );
                            let art_rect =
                                Rect::from_min_size(r.min + vec2(5., 5.), vec2(w - 10., 139.));
                            if !self.thumbnail(ui, &d.card_id, art_rect) {
                                let info = if d.card_type == "MINION" {
                                    format!("Tier {}\n{} / {}", d.tier, d.attack, d.health)
                                } else if d.is_pool_spell {
                                    format!("Tier {}\n{} gold", d.tier, d.cost)
                                } else {
                                    "Hero".to_owned()
                                };
                                p.text(
                                    art_rect.center(),
                                    Align2::CENTER_CENTER,
                                    info,
                                    FontId::proportional(16.),
                                    LILAC,
                                );
                            }
                            let mut job = egui::text::LayoutJob::simple(
                                d.name.clone(),
                                FontId::proportional(15.),
                                if active { HONEY } else { CREAM },
                                w - 12.,
                            );
                            job.wrap.max_rows = 2;
                            let text = ui.fonts(|f| f.layout_job(job));
                            p.galley(
                                r.center_bottom()
                                    - vec2(text.size().x * 0.5, 25. + text.size().y * 0.5),
                                text,
                                CREAM,
                            );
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
}
pub(super) fn timeline(ui: &mut Panel, tape: &Tape, step: &mut usize) {
    if tape.fights.is_empty() {
        return;
    }
    let width = ((ui.available_width() + 5.) / tape.fights.len() as f32 - 5.)
        .clamp(42., 77.)
        .floor();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        for (turn, result) in &tape.fights {
            let active = tape.steps[*step].state.turn == *turn;
            let col = match result.as_str() {
                "Win" => AQUA,
                "Loss" => ROSE,
                _ => LILAC,
            };
            let (r, res) = ui.allocate_exact_size(vec2(width, 43.), Sense::click());
            let p = ui.painter();
            p.rect_filled(
                r,
                7.,
                SURFACE.lerp_to_gamma(col, if active || res.hovered() { 0.21 } else { 0.055 }),
            );
            if active {
                p.rect_stroke(r, 7., Stroke::new(1.5_f32, HONEY), StrokeKind::Inside);
            }
            p.text(
                r.center() - vec2(0., 8.),
                Align2::CENTER_CENTER,
                format!("T{turn}"),
                FontId::proportional(15.),
                CREAM,
            );
            p.text(
                r.center() + vec2(0., 9.),
                Align2::CENTER_CENTER,
                result,
                FontId::proportional(12.),
                col,
            );
            if res
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("Jump to turn {turn}"))
                .clicked()
                && let Some(i) = tape.steps.iter().position(|s| s.state.turn == *turn)
            {
                *step = i;
            }
        }
    });
}
