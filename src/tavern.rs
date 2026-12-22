//! Shared artwork, type and interactive match history for the desktop client.
use super::*;
use egui::{
    Align2, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2,
};
pub(super) const CREAM: Color = Color::from_rgb(246, 242, 252);
pub(super) const EDGE_LINE: Color = Color::from_rgb(58, 52, 79);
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
    for (key, family) in [("segoeuib", title), ("segoeui", body)] {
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
        "Battlegrounds",
        FontId::proportional(12.5),
        MUTED,
    );
}
pub(super) fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(Text::new(label).size(16.).color(INK).strong())
        .fill(AQUA)
        .stroke(Stroke::NONE)
        .corner_radius(8.)
        .min_size(vec2(130., 34.))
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
#[derive(Default)]
pub(super) struct Landscape(Option<TextureHandle>);
impl Landscape {
    fn banner(&mut self, ui: &mut Panel, height: f32) -> Rect {
        let t = self.0.get_or_insert_with(|| {
            let im = image::load_from_memory(include_bytes!("../assets/tavern.png"))
                .expect("embedded illustration")
                .into_rgba8();
            ui.ctx().load_texture(
                "tavern",
                egui::ColorImage::from_rgba_unmultiplied(
                    [im.width() as usize, im.height() as usize],
                    &im,
                ),
                Default::default(),
            )
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let aspect = r.aspect_ratio() / t.aspect_ratio();
        let h = 1. / aspect.max(1.);
        let y = (1. - h) * 0.5;
        let w = aspect.min(1.);
        let x = (1. - w) * 0.69;
        egui::Image::new(&*t)
            .uv(Rect::from_min_max(pos2(x, y), pos2(x + w, y + h)))
            .corner_radius(12)
            .paint_at(ui, r);
        let p = ui.painter();
        // Fade the artwork behind variable-length names at narrow widths.
        let mut fade = egui::Mesh::default();
        for (x, alpha) in [(0., 205), (0.40, 170), (0.80, 20)] {
            for y in [r.top() + 1., r.bottom() - 1.] {
                fade.colored_vertex(
                    pos2(r.left() + x * r.width(), y),
                    Color::from_rgba_unmultiplied(16, 14, 29, alpha),
                );
            }
        }
        for i in [0, 2] {
            fade.add_triangle(i, i + 1, i + 2);
            fade.add_triangle(i + 1, i + 2, i + 3);
        }
        p.add(egui::Shape::mesh(fade));
        p.rect_stroke(r, 12., Stroke::new(1.0_f32, EDGE_LINE), StrokeKind::Inside);
        r
    }
}
/// Recent results for one mode: three figures and a placement line.
fn trend(ui: &mut Panel, mode: &str, games: &[&Finish]) {
    let duos = mode == "duos";
    let wins = games.iter().filter(|g| g.place == 1).count();
    let top = games
        .iter()
        .filter(|g| g.place <= if duos { 2 } else { 4 })
        .count();
    let n = games.len() as f32;
    let avg = games.iter().map(|g| g.place).sum::<i32>() as f32 / n;
    box_ui(ui, |ui| {
        ui.horizontal(|ui| {
            heading(ui, if duos { "Duos" } else { "Solo" });
            ui.label(
                Text::new(match games.len() {
                    1 => "Last game".into(),
                    n => format!("Last {n} games"),
                })
                .size(14.5)
                .color(MUTED),
            );
        });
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
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.), Sense::hover());
        let p = ui.painter();
        let worst = if duos { 4 } else { 8 };
        let chart = Rect::from_min_max(r.min + vec2(30., 12.), r.max - vec2(8., 10.));
        let y = |place: i32| {
            chart.top() + chart.height() * ((place - 1) as f32 / (worst - 1) as f32).clamp(0., 1.)
        };
        for place in [1, if duos { 2 } else { 4 }, worst] {
            p.line_segment(
                [pos2(chart.left(), y(place)), pos2(chart.right(), y(place))],
                Stroke::new(1.0_f32, EDGE_LINE),
            );
            p.text(
                pos2(chart.left() - 10., y(place)),
                Align2::RIGHT_CENTER,
                format!("#{place}"),
                FontId::proportional(12.5),
                MUTED,
            );
        }
        let gap = chart.width() / n;
        let at = |i: usize, g: &Finish| pos2(chart.left() + (i as f32 + 0.5) * gap, y(g.place));
        // Oldest on the left.
        let line = games.iter().rev().enumerate().collect::<Vec<_>>();
        for pair in line.windows(2) {
            p.line_segment(
                [at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1)],
                Stroke::new(2.0_f32, MUTED),
            );
        }
        for (i, g) in line {
            let c = at(i, g);
            let hit = ui.interact(
                Rect::from_center_size(pos2(c.x, r.center().y), vec2(gap, r.height())),
                ui.id().with((mode, i)),
                Sense::hover(),
            );
            p.circle_filled(c, 7., SURFACE);
            p.circle_filled(
                c,
                if hit.hovered() { 6.5 } else { 4.5 },
                if g.place == 1 { AQUA } else { CREAM },
            );
            hit.on_hover_text(format!(
                "#{}   {}\n{}   ·   Turn {}",
                g.place, g.hero, g.start, g.turn
            ));
        }
    });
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
                p.circle_filled(c, 12., if *done { AQUA } else { LIFT });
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
        let r = self.landscape.banner(ui, 154.);
        let left = r.left() + 24.;
        let room = r.width() * 0.62;
        let p = ui.painter();
        p.text(
            pos2(left, r.top() + 27.),
            Align2::LEFT_CENTER,
            format!(
                "Latest match  ·  {}  ·  #{}",
                if g.mode == "duos" { "Duos" } else { "Solo" },
                g.place
            ),
            FontId::proportional(14.5),
            MUTED,
        );
        let font = display((r.width() / 28.).clamp(23., 32.));
        let area = p.text(
            pos2(left, r.top() + 55.),
            Align2::LEFT_CENTER,
            fit(ui, &g.hero, font.clone(), room),
            font,
            CREAM,
        );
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
        let line = if g.build.is_empty() {
            format!("Turn {}", g.turn)
        } else {
            format!("Turn {}  ·  {}", g.turn, g.build)
        };
        p.text(
            pos2(left, r.top() + 83.),
            Align2::LEFT_CENTER,
            fit(ui, &line, FontId::proportional(16.), room),
            FontId::proportional(16.),
            CREAM,
        );
        let latest = self
            .records
            .iter()
            .position(|(name, _)| *name == progress::record_name(&g));
        let button = Rect::from_min_size(pos2(left, r.top() + 104.), vec2(138., 34.));
        if let Some(i) = latest
            && ui.put(button, primary("Review match")).clicked()
        {
            open = Some(i);
        }
        ui.advance_cursor_after_rect(r);
        ui.add_space(4.);
        let wide = ui.available_width() > 760.;
        ui.columns(if wide { 2 } else { 1 }, |cols| {
            let last = cols.len() - 1;
            self.lesson(&mut cols[0]);
            for mode in ["duos", "solo"] {
                let games = self
                    .games
                    .iter()
                    .filter(|g| g.mode == mode)
                    .collect::<Vec<_>>();
                if !games.is_empty() {
                    trend(&mut cols[0], mode, &games);
                }
            }
            self.session(&mut cols[last]);
        });
        if !self.records.is_empty() {
            ui.add_space(8.);
            bar(ui, |ui| {
                heading(ui, "Recent matches");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open replays").clicked() {
                        self.page = REPLAY;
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
                        p.rect_filled(r, 12., SURFACE.lerp_to_gamma(LIFT, hover));
                        p.rect_stroke(
                            r,
                            12.,
                            Stroke::new(1.0_f32, EDGE_LINE.lerp_to_gamma(MUTED, hover)),
                            StrokeKind::Inside,
                        );
                        let (date, summary) = name.split_once(" · ").unwrap_or(("", name));
                        let (place, hero) = summary.split_once(' ').unwrap_or(("", summary));
                        let c = r.min + vec2(14., 18.);
                        let col = if place == "#1" { AQUA } else { CREAM };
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
                            self.art
                                .strip(ui, &s.state.board, c + vec2(0., 83.), size, res.id);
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
            self.open_step(i, 0);
        }
    }
    fn welcome(&mut self, ui: &mut Panel) {
        let r = self.landscape.banner(ui, 154.);
        let left = r.left() + 24.;
        let p = ui.painter();
        p.text(
            pos2(left, r.center().y - 14.),
            Align2::LEFT_CENTER,
            "Welcome to BobAI",
            display(30.),
            CREAM,
        );
        p.text(
            pos2(left, r.center().y + 18.),
            Align2::LEFT_CENTER,
            "Advice beside the game, and a replay of every decision after it.",
            FontId::proportional(16.),
            CREAM,
        );
        ui.add_space(4.);
        checklist(
            ui,
            &[
                (
                    self.progress.logging == Some(true),
                    "Turn on Hearthstone logging",
                    "BobAI reads the game's own log and never touches the game.",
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
    pub(super) fn gallery(
        &mut self,
        ui: &mut Panel,
        cards: &[&bobai::model::Def],
        selected: &mut usize,
        filter: impl std::hash::Hash,
    ) {
        let cols = (ui.available_width() / 118.).floor().clamp(2., 7.) as usize;
        let gap = 8.;
        let w = ((ui.available_width() - 12. + gap) / cols as f32 - gap).floor();
        let h = 198.;
        egui::ScrollArea::vertical()
            .id_salt(filter)
            .auto_shrink([false, false])
            .show_rows(ui, h, cards.len().div_ceil(cols), |ui, range| {
                for row in range {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (i, d) in cards.iter().enumerate().skip(row * cols).take(cols) {
                            let (r, res) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            let p = ui.painter_at(r);
                            let active = i == *selected;
                            let accent = if active {
                                AQUA
                            } else if res.hovered() {
                                MUTED
                            } else {
                                EDGE_LINE
                            };
                            p.rect_filled(r, 10., if active { LIFT } else { SURFACE });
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
                                    MUTED,
                                );
                            }
                            let mut job = egui::text::LayoutJob::simple(
                                d.name.clone(),
                                FontId::proportional(15.),
                                CREAM,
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
