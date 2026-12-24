//! A whole Duos game on this page, against computer players.
//!
//! Cards move the way they do in Hearthstone: drag to buy, play, sell, pass and
//! reorder. The game itself runs on its own thread, so nothing here ever waits.
use super::*;
use egui::{Align2, FontId, Id, Key, Pos2, Rect, Sense, Stroke, StrokeKind, pos2};
use mechabob::{
    game::{
        engine::Act,
        practice::{Order, Practice, Scene, Skill, follow, offers},
        rules::Rules,
    },
    insights::Fight,
    planner::{self, Action, Partner},
};
use replay::{face, tile_size};

#[derive(Clone)]
struct Hero {
    index: usize,
    name: String,
    id: String,
    armor: i32,
    power: String,
    text: String,
}
enum Ask {
    Deal(u64),
    Start(u64, usize, Skill),
    Order(Order),
    Advise,
    /// Follows the advisor for this many turns. For previews.
    Auto(usize),
}
enum Tell {
    Heroes(Vec<Hero>),
    Scene(Box<Scene>),
    Advice(Vec<Action>),
}
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Tavern,
    Board,
    Hand,
}
/// What happens once a target is chosen.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// A card from hand, for this place on the board.
    Play(i32, usize),
    Activate(i32),
    /// The hero's own power, or the second one.
    Power(usize),
}
struct Aiming {
    source: Source,
    half: Option<usize>,
    aims: Vec<i32>,
}
#[derive(Default)]
pub(super) struct Table {
    link: Option<(mpsc::Sender<Ask>, mpsc::Receiver<Tell>)>,
    skill: Skill,
    seed: u64,
    heroes: Vec<Hero>,
    scene: Option<Box<Scene>>,
    /// Orders sent and not answered yet.
    waiting: usize,
    /// Advice asked for. Nobody has to wait for that.
    asked: usize,
    fighting: bool,
    hints: bool,
    hint: Option<Vec<Action>>,
    drag: Option<(i32, Zone)>,
    aiming: Option<Aiming>,
    /// A Choose One card that still needs its half.
    halves: Option<Source>,
    report: bool,
    /// When the report was closed, so one Enter too many ends no turn.
    closed: Option<Instant>,
    tested: bool,
}
fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(7, |d| d.as_nanos() as u64)
}
fn advise(s: &Scene, cat: &Catalog) -> Vec<Action> {
    let seen = mechabob::log::Seen {
        turn: s.state.turn,
        board: s.partner.clone(),
        ..Default::default()
    };
    let partner = Partner::new(&s.state, cat, Some(&seen), None);
    planner::advise(&s.state, cat, None, &partner, &mut vec![])
}
/// Owns the game. Ends when the page drops its side of the channel.
fn host(cat: &Catalog, asks: &mpsc::Receiver<Ask>, tell: &mpsc::Sender<Tell>, ctx: &egui::Context) {
    let rules = Rules::new(cat);
    let mut game: Option<Practice> = None;
    while let Ok(ask) = asks.recv() {
        let answer = match (ask, &mut game) {
            (Ask::Deal(seed), _) => Tell::Heroes(
                offers(&rules, cat, seed)
                    .into_iter()
                    .map(|index| {
                        let h = &rules.heroes[index];
                        let power = cat.cards.get(&rules.get(h.power).key);
                        Hero {
                            index,
                            name: h.name.clone(),
                            id: h.key.clone(),
                            armor: h.armor,
                            power: power.map_or_else(String::new, |d| d.name.clone()),
                            text: power.map_or_else(String::new, |d| d.text.clone()),
                        }
                    })
                    .collect(),
            ),
            (Ask::Start(seed, hero, skill), game) => {
                let g = Practice::new(&rules, cat, seed, Some(hero), skill);
                let scene = g.scene();
                *game = Some(g);
                Tell::Scene(Box::new(scene))
            }
            (Ask::Order(order), Some(g)) => {
                g.obey(order);
                Tell::Scene(Box::new(g.scene()))
            }
            (Ask::Advise, Some(g)) => Tell::Advice(advise(&g.scene(), cat)),
            (Ask::Auto(turns), Some(g)) => {
                for turn in 0..turns {
                    for _ in 0..30 {
                        let s = g.scene();
                        let plan = advise(&s, cat);
                        let Some(act) = plan.first().and_then(|a| follow(a, &s)) else {
                            break;
                        };
                        g.obey(Order::Act(act, None));
                        if g.scene().refused.is_some() {
                            break;
                        }
                    }
                    if turn + 1 < turns {
                        g.obey(Order::End);
                    }
                }
                Tell::Scene(Box::new(g.scene()))
            }
            _ => continue,
        };
        if tell.send(answer).is_err() {
            break;
        }
        ctx.request_repaint();
    }
}
/// Place of the card nearest to a point, counted from one.
fn slot(x: f32, centers: &[f32]) -> usize {
    centers.iter().filter(|c| **c < x).count() + 1
}
/// Left edges of cards in the middle of a zone. They overlap when it is full.
fn spread(zone: Rect, n: usize, w: f32) -> Vec<f32> {
    if n == 0 {
        return vec![];
    }
    let step = if n > 1 {
        (w + 8.).min((zone.width() - w) / (n - 1) as f32)
    } else {
        0.
    };
    let left = zone.center().x - (step * (n - 1) as f32 + w) / 2.;
    (0..n).map(|i| left + step * i as f32).collect()
}
/// A curve from the card to the pointer.
fn arrow(p: &egui::Painter, from: Pos2, to: Pos2, color: Color) {
    let lift = (from.distance(to) * 0.25).min(90.);
    let bend = from.lerp(to, 0.5) - vec2(0., lift);
    let at = |t: f32| from.lerp(bend, t).lerp(bend.lerp(to, t), t);
    let points = (0..=24)
        .map(|i| at(i as f32 / 24. * 0.96))
        .collect::<Vec<_>>();
    p.add(egui::Shape::line(
        points.clone(),
        Stroke::new(9.0_f32, INK.gamma_multiply(0.7)),
    ));
    p.add(egui::Shape::line(points, Stroke::new(5.0_f32, color)));
    let way = (to - at(0.9)).normalized();
    let side = way.rot90();
    p.add(egui::Shape::convex_polygon(
        vec![to, to - way * 20. + side * 11., to - way * 20. - side * 11.],
        color,
        Stroke::new(2.0_f32, INK),
    ));
}
fn outcome(won: Option<bool>) -> (&'static str, Color) {
    match won {
        Some(true) => ("Won", AQUA),
        Some(false) => ("Lost", ROSE),
        None => ("Tied", MUTED),
    }
}
impl Table {
    /// Something is still on its way. Previews wait for it.
    pub(super) fn busy(&self) -> bool {
        self.waiting + self.asked > 0
    }
    /// The table is about to change.
    fn moving(&self) -> bool {
        self.waiting > 0
    }
    fn send(&mut self, ask: Ask) {
        let Some((tx, _)) = &self.link else { return };
        let count = match ask {
            Ask::Advise => &mut self.asked,
            _ => &mut self.waiting,
        };
        if tx.send(ask).is_ok() {
            *count += 1;
        }
    }
    fn deal(&mut self, seed: u64) {
        self.seed = seed;
        self.heroes.clear();
        self.scene = None;
        self.calm();
        self.report = false;
        self.send(Ask::Deal(seed));
    }
    /// Forgets anything half-done with the pointer.
    fn calm(&mut self) {
        self.drag = None;
        self.aiming = None;
        self.halves = None;
    }
    fn order(&mut self, order: Order) {
        // One at a time, so an order never meets a table it was not meant for.
        if self.moving() {
            return;
        }
        self.calm();
        self.hint = None;
        self.fighting = order == Order::End;
        self.send(Ask::Order(order));
    }
    fn act(&mut self, act: Act) {
        self.order(Order::Act(act, None));
    }
    /// Uses a card or asks for whatever is still missing: a half, then a target.
    fn begin(&mut self, source: Source, half: Option<usize>) {
        let Some(scene) = &self.scene else { return };
        let aims = match source {
            Source::Power(n) => {
                let Some(power) = scene.powers.get(n) else {
                    return;
                };
                if power.aims == [0] {
                    return self.finish(source, half, 0);
                }
                power.aims.clone()
            }
            Source::Play(id, _) | Source::Activate(id) => {
                let Some(uses) = scene.uses.get(&id) else {
                    return;
                };
                if uses.len() > 1 && half.is_none() {
                    self.halves = Some(source);
                    return;
                }
                uses.get(half.unwrap_or(0))
                    .map(|u| u.aims.clone())
                    .unwrap_or_default()
            }
        };
        self.halves = None;
        if aims.is_empty() {
            self.finish(source, half, 0);
        } else {
            self.aiming = Some(Aiming { source, half, aims });
        }
    }
    fn finish(&mut self, source: Source, half: Option<usize>, target: i32) {
        let act = match source {
            Source::Play(id, at) => Act::Play(id, target, at),
            Source::Activate(id) => Act::Activate(id, target),
            Source::Power(0) => Act::Power(target),
            Source::Power(_) => Act::Second(target),
        };
        self.order(Order::Act(act, half));
    }
}
impl Desk {
    fn table_poll(&mut self, ctx: &egui::Context) {
        let t = &mut self.table;
        if t.link.is_none() {
            let (tx, asks) = mpsc::channel();
            let (tell, rx) = mpsc::channel();
            let (cat, ctx) = (self.cat.clone(), ctx.clone());
            thread::spawn(move || host(&cat, &asks, &tell, &ctx));
            t.link = Some((tx, rx));
            t.waiting = 0;
            let first = match env::var("BOBAI_TEST_SEED") {
                Ok(n) if self.shot.is_some() => n.parse().unwrap_or(11),
                _ if self.shot.is_some() => 11,
                _ => seed(),
            };
            t.deal(first);
        }
        loop {
            let Some((_, rx)) = &t.link else { return };
            match rx.try_recv() {
                Ok(tell) => {
                    let count = match tell {
                        Tell::Advice(_) => &mut t.asked,
                        _ => &mut t.waiting,
                    };
                    *count = count.saturating_sub(1);
                    match tell {
                        Tell::Heroes(h) => t.heroes = h,
                        // About a table that is gone by now.
                        Tell::Advice(_) if t.moving() || t.heroes.is_empty() => {}
                        Tell::Scene(_) if t.heroes.is_empty() => {}
                        Tell::Advice(plan) => t.hint = Some(plan),
                        Tell::Scene(scene) => {
                            if let Some(why) = scene.refused {
                                self.status = why.into();
                            }
                            if t.waiting == 0 {
                                t.report = std::mem::take(&mut t.fighting) && scene.place.is_none();
                            }
                            let open = scene.place.is_none();
                            t.scene = Some(scene);
                            t.hint = None;
                            if t.hints && open {
                                t.send(Ask::Advise);
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    // The engine met something it could not play.
                    self.status = "This practice game stopped by mistake. Starting another.".into();
                    let skill = t.skill;
                    *t = Table {
                        skill,
                        ..Default::default()
                    };
                    return;
                }
            }
        }
    }
    pub(super) fn table_keys(&mut self, ctx: &egui::Context) {
        let t = &mut self.table;
        let Some(scene) = &t.scene else { return };
        let hit = |key| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(key));
        if hit(Key::Escape) {
            t.calm();
            t.report = false;
            return;
        }
        if t.report {
            if hit(Key::Enter) || hit(Key::Space) {
                t.report = false;
                t.closed = Some(Instant::now());
            }
            return;
        }
        if scene.place.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Z)) {
            if scene.undo > 0 {
                t.order(Order::Undo);
            }
            return;
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
        ];
        let (cards, pick) = if scene.state.choices.is_empty() {
            (&scene.state.shop, false)
        } else {
            (&scene.state.choices, true)
        };
        let card = digits
            .into_iter()
            .zip(cards)
            .find(|(k, _)| hit(*k))
            .map(|(_, c)| c.entity_id);
        if let Some(id) = card {
            t.act(if pick { Act::Pick(id) } else { Act::Buy(id) });
        } else if hit(Key::R) {
            t.act(Act::Roll);
        } else if hit(Key::U) {
            t.act(Act::Level);
        } else if hit(Key::F) {
            t.act(Act::Freeze);
        } else if hit(Key::Enter) {
            if t.closed.is_none_or(|c| c.elapsed().as_millis() > 800) {
                t.order(Order::End);
            }
        } else if hit(Key::Space) {
            self.table_hints();
        }
    }
    fn table_hints(&mut self) {
        let t = &mut self.table;
        t.hints = !t.hints;
        if t.hints && t.hint.is_none() {
            t.send(Ask::Advise);
        }
    }
    pub(super) fn practice_page(&mut self, ui: &mut Panel) {
        self.table_poll(ui.ctx());
        self.table_preview();
        let Some(scene) = self.table.scene.take() else {
            return self.table_heroes(ui);
        };
        if scene.place.is_some() {
            self.table_over(ui, &scene);
        } else {
            self.table_play(ui, &scene);
            if self.table.report {
                self.table_report(ui.ctx(), &scene);
            }
        }
        // A new game leaves no scene behind.
        if self.table.scene.is_none() && self.table.heroes.is_empty() {
            return;
        }
        self.table.scene.get_or_insert(scene);
    }
    fn table_heroes(&mut self, ui: &mut Panel) {
        ui.label(
            Text::new("Play a full Duos game here, without a queue. Take moves back, try a turn again and see your odds after every fight.")
                .color(MUTED),
        );
        ui.add_space(4.);
        ui.columns(2, |cols| {
            for (ui, (skill, name, detail)) in cols.iter_mut().zip([
                (
                    Skill::Quick,
                    "Quick opponents",
                    "They take the best-looking move and answer at once.",
                ),
                (
                    Skill::Thoughtful,
                    "Thoughtful opponents",
                    "They try moves out in their heads first. Late turns take a moment.",
                ),
            ]) {
                if choice(ui, self.table.skill == skill, name, detail) {
                    self.table.skill = skill;
                }
            }
        });
        ui.add_space(8.);
        let heroes = self.table.heroes.clone();
        if heroes.is_empty() {
            ui.horizontal(|ui| {
                working(ui, 20.);
                ui.label("Setting the table…");
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.label(Text::new("Choose a hero").font(display(20.)).color(CREAM));
            if ui.button("Other heroes").clicked() {
                self.table.deal(seed());
            }
        });
        ui.add_space(4.);
        let mut chosen = None;
        let width = ui.available_width();
        let cols = if width < 700. { 2 } else { 4 };
        let each = (width - 24.) / cols as f32;
        let w = (each * 0.6).min(156.);
        let high = w * 1.22 + 148.;
        let lines = heroes.len().div_ceil(cols);
        let (table, _) =
            ui.allocate_exact_size(vec2(width, high * lines as f32 + 20.), Sense::hover());
        mat(ui.painter(), table);
        for (i, h) in heroes.iter().enumerate() {
            let r = Rect::from_min_size(
                table.min
                    + vec2(
                        12. + (i % cols) as f32 * each,
                        10. + (i / cols) as f32 * high,
                    ),
                vec2(each, high),
            );
            let res = ui
                .interact(r.shrink(4.), ui.id().with(("hero", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hot = res.hovered();
            let window = Rect::from_center_size(
                pos2(
                    r.center().x,
                    r.top() + 10. + w * 0.61 - if hot { 3. } else { 0. },
                ),
                vec2(w, w * 1.22),
            );
            let look = Look {
                ring: hot.then_some(HONEY),
                ..Default::default()
            };
            self.art.frame(ui, &h.id, window, true, look);
            let p = ui.painter().with_clip_rect(r);
            let mid = r.center().x;
            let top = r.top() + 10. + w * 1.22;
            p.text(
                pos2(mid, top + 22.),
                Align2::CENTER_CENTER,
                fit(ui, &h.name, display(18.5), each - 16.),
                display(18.5),
                if hot { HONEY } else { CREAM },
            );
            let line = format!("{}, {} armor", h.power, h.armor);
            p.text(
                pos2(mid, top + 44.),
                Align2::CENTER_CENTER,
                fit(ui, &line, FontId::proportional(14.), each - 16.),
                FontId::proportional(14.),
                HONEY,
            );
            let mut job = egui::text::LayoutJob::simple(
                h.text.clone(),
                FontId::proportional(14.),
                Color::from_rgb(208, 216, 230),
                each - 26.,
            );
            job.halign = egui::Align::Center;
            job.wrap.max_rows = 4;
            let text = ui.fonts(|f| f.layout_job(job));
            p.galley(pos2(mid, top + 56.), text, MUTED);
            if res.clicked() {
                chosen = Some(h.index);
            }
        }
        ui.add_space(6.);
        ui.small("No trinkets, and only heroes and Timewarped cards the engine fully knows. Other cards it plays only in part carry a ≈ sign.");
        if let Some(hero) = chosen
            && !self.table.moving()
        {
            let (seed, skill) = (self.table.seed, self.table.skill);
            self.table.send(Ask::Start(seed, hero, skill));
        }
    }
    /// The four teams, with the next opponent marked.
    fn table_rivals(&mut self, ui: &mut Panel, scene: &Scene) {
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::hover());
        let w = line.width() / 4.;
        let left = scene.rivals.iter().filter(|t| t.place == 0).count();
        for (i, t) in scene.rivals.iter().enumerate() {
            let r = Rect::from_min_size(pos2(line.left() + i as f32 * w, line.top()), vec2(w, 58.));
            let out = t.place > 0;
            if t.next && !out {
                // Lamplight falls on the next opponent.
                glow(
                    ui.painter(),
                    pos2(r.left() + 46., r.center().y),
                    vec2(86., 44.),
                    Color::from_rgba_unmultiplied(243, 168, 84, 120),
                );
            }
            for (n, id) in t.faces.iter().enumerate() {
                let c = pos2(r.left() + 25. + n as f32 * 38., r.center().y - 1.);
                self.art.medal(ui, id, c, vec2(21., 25.), t.mine);
                if out {
                    ui.painter().add(egui::epaint::EllipseShape::filled(
                        c,
                        vec2(22., 26.),
                        INK.gamma_multiply(0.72),
                    ));
                }
            }
            let p = ui.painter().with_clip_rect(r);
            let edge = r.left() + 96.;
            let (label, color) = if out {
                ("", MUTED)
            } else if left == 1 {
                ("1st", HONEY)
            } else if t.mine {
                ("You", CREAM)
            } else if t.next {
                ("Next", HONEY)
            } else {
                ("", MUTED)
            };
            if out {
                p.text(
                    pos2(edge, r.center().y),
                    Align2::LEFT_CENTER,
                    ordinal(t.place as i32),
                    display(17.),
                    MUTED,
                );
            } else {
                let hp = (t.hp + t.armor).max(0);
                gem(&p, pos2(r.left() + 45., r.bottom() - 11.), 10., hp, HEALTH);
                p.text(
                    pos2(edge, r.center().y - 1.),
                    Align2::LEFT_CENTER,
                    label,
                    display(17.),
                    color,
                );
            }
            let met = scene
                .record
                .iter()
                .rev()
                .find(|f| f.enemy == i && !f.ghost && !t.mine);
            let art = &mut self.art;
            ui.interact(r, ui.id().with(("team", i)), Sense::hover())
                .on_hover_ui(|ui| {
                    ui.set_max_width(620.);
                    ui.label(
                        Text::new(format!(
                            "{} · Tier {}     {} · Tier {}",
                            t.names[0], t.tiers[0], t.names[1], t.tiers[1]
                        ))
                        .color(CREAM),
                    );
                    match met {
                        Some(f) => {
                            ui.small(format!("Boards from turn {}", f.turn));
                            for b in &f.theirs {
                                art.row(ui, "", "", b, |_| None);
                            }
                        }
                        None if !t.mine => {
                            ui.small("Not met yet");
                        }
                        None => {}
                    }
                });
        }
        ui.add_space(4.);
    }
    fn table_play(&mut self, ui: &mut Panel, scene: &Scene) {
        self.table_rivals(ui, scene);
        let s = &scene.state;
        let mut back = None;
        let mut leave = false;
        let mut peek = false;
        let mut undo = false;
        bar(ui, |ui| {
            ui.label(
                Text::new(format!("Turn {}", s.turn))
                    .font(display(18.))
                    .color(CREAM),
            );
            // Every fight so far. Selecting one goes back to its turn.
            ui.spacing_mut().item_spacing.x = 3.;
            for f in &scene.record {
                let (word, color) = outcome(f.won);
                let (r, res) = ui.allocate_exact_size(vec2(22., 26.), Sense::click());
                let p = ui.painter();
                let size = if res.hovered() { 11. } else { 9.5 };
                if f.won == Some(false) {
                    p.circle_stroke(r.center(), size - 1., Stroke::new(2.0_f32, color));
                } else {
                    p.circle_filled(r.center(), size, color);
                }
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    f.turn,
                    display(11.5),
                    if f.won == Some(false) { color } else { INK },
                );
                if res
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!(
                        "Turn {} · {word} · {}% to win\nGo back to this turn. The turns after it are forgotten.",
                        f.turn, f.odds[0]
                    ))
                    .clicked()
                {
                    back = Some(f.turn);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                leave = ui.button("New game").clicked();
                undo = ui
                    .add_enabled(scene.undo > 0, egui::Button::new("Take back"))
                    .on_hover_text("Ctrl Z")
                    .clicked();
                peek = ui
                    .add(
                        egui::Button::new("Ask MechaBob")
                            .selected(self.table.hints)
                            .corner_radius(7),
                    )
                    .on_hover_text("Space")
                    .clicked();
            });
        });
        ui.add_space(2.);
        let width = ui.available_width();
        let side = if width > 860. { 124. } else { 92. };
        let w = ((width - 2. * side - 24. - 6. * 8.) / 7.)
            .clamp(56., 108.)
            .floor();
        let size = tile_size(w);
        let high = size.y + 20.;
        let (table, _) = ui.allocate_exact_size(vec2(width, 3. * high + 14.), Sense::hover());
        mat(ui.painter(), table);
        let zone = |i: usize| {
            Rect::from_min_size(
                table.min + vec2(7., 7. + i as f32 * high),
                vec2(width - 14., high),
            )
        };
        ui.spacing_mut().item_spacing.y = 6.;
        let (tavern, board, hand) = (zone(0), zone(1), zone(2));
        for r in [board, hand] {
            ui.painter().line_segment(
                [r.left_top() + vec2(14., 0.), r.right_top() - vec2(14., 0.)],
                Stroke::new(1.0_f32, Color::from_rgba_unmultiplied(214, 160, 100, 60)),
            );
        }
        let middle = |r: Rect| {
            Rect::from_min_max(
                pos2(r.left() + side + 8., r.top()),
                pos2(r.right() - side - 8., r.bottom()),
            )
        };
        let pointer = ui.ctx().pointer_latest_pos().unwrap_or(pos2(-1., -1.));
        let busy = self.table.moving();
        let offer = !s.choices.is_empty();
        let drag = self.table.drag;
        let aims = self
            .table
            .aiming
            .as_ref()
            .map(|a| a.aims.clone())
            .or_else(|| {
                // A spell points at its target while it is dragged.
                let (id, Zone::Hand) = drag? else { return None };
                let uses = scene.uses.get(&id)?;
                let spell = s.get(id).is_some_and(|c| !c.minion());
                (spell && uses.len() == 1 && !uses[0].aims.is_empty()).then(|| uses[0].aims.clone())
            });
        let from = |z| drag.is_some_and(|d| d.1 == z);
        let own = Rect::from_min_max(pos2(hand.right() - side, hand.top()), hand.max);
        let cat = self.cat.clone();
        let magnetic = |id: i32| {
            s.get(id)
                .and_then(|c| cat.cards.get(&c.card_id))
                .is_some_and(|d| d.has("MAGNETIC"))
        };
        // Zones light up when a card may be dropped there.
        for (r, on, color) in [
            (tavern, from(Zone::Board), ROSE),
            (board, from(Zone::Hand) && aims.is_none(), HONEY),
            (hand, from(Zone::Tavern), HONEY),
        ] {
            if !on {
                continue;
            }
            let over = r.contains(pointer);
            let p = ui.painter();
            let r = r.shrink(4.);
            p.rect_filled(r, 9., color.gamma_multiply(if over { 0.16 } else { 0.06 }));
            let wide = if over { 2.5 } else { 1.2_f32 };
            p.rect_stroke(
                r,
                9.,
                Stroke::new(wide, color.gamma_multiply(if over { 1. } else { 0.6 })),
                StrokeKind::Inside,
            );
        }
        let hint = self.table.hint.clone().filter(|_| self.table.hints);
        let bob = hint.as_ref().and_then(|p| p.first()).cloned();
        let mut act = None;
        let mut begin = None;
        let mut target = None;
        let mut picked_up = None;
        let slide = if self.settings.motion { 0.14 } else { 0. };
        let rows = [
            (
                Zone::Tavern,
                tavern,
                if offer { &s.choices } else { &s.shop },
            ),
            (Zone::Board, board, &s.board),
            (Zone::Hand, hand, &s.hand),
        ];
        let mut centers = vec![];
        // The card that is aimed, and where its arrow begins.
        let held = drag
            .map(|d| d.0)
            .or_else(|| match self.table.aiming.as_ref()?.source {
                Source::Play(id, _) | Source::Activate(id) => Some(id),
                Source::Power(_) => None,
            });
        let mut start = None;
        for (zone, r, cards) in rows {
            let room = middle(r);
            let rest = cards
                .iter()
                // A card that is aimed stays where it is.
                .filter(|c| aims.is_some() || drag.is_none_or(|d| d != (c.entity_id, zone)))
                .collect::<Vec<_>>();
            // Make room where a card would land.
            let mut gap_at = None;
            if zone == Zone::Board {
                let xs = spread(room, rest.len(), w);
                centers = xs.iter().map(|x| x + w / 2.).collect::<Vec<_>>();
                let lands = board.contains(pointer)
                    && drag.is_some_and(|(id, z)| {
                        z == Zone::Board
                            || z == Zone::Hand
                                && s.board.len() < 7
                                && s.get(id).is_some_and(Card::minion)
                    });
                let joins = drag.is_some_and(|(id, _)| magnetic(id))
                    && rest
                        .iter()
                        .zip(&centers)
                        .any(|(c, x)| c.is("MECHANICAL") && (pointer.x - x).abs() < w * 0.3);
                if lands && !joins {
                    gap_at = Some(slot(pointer.x, &centers) - 1);
                }
            }
            let xs = spread(room, rest.len() + usize::from(gap_at.is_some()), w);
            for (i, c) in rest.iter().enumerate() {
                let n = i + usize::from(gap_at.is_some_and(|g| i >= g));
                let id = Id::new(("table card", zone as usize, c.entity_id));
                let x = ui
                    .ctx()
                    .animate_value_with_time(id.with("x"), xs[n] - room.left(), slide)
                    + room.left();
                let at = Rect::from_min_size(pos2(x, r.top() + 10.), size);
                let res = ui.interact(at, id, Sense::click_and_drag());
                let source = held == Some(c.entity_id);
                if source {
                    start = Some(at.center_top() + vec2(0., 8.));
                }
                let aimed = aims
                    .as_ref()
                    .filter(|_| !source)
                    .map(|a| a.contains(&c.entity_id));
                let hinted = bob.as_ref().is_some_and(|a| {
                    a.kind != "FREEZE"
                        && (a.target_entity_id == c.entity_id
                            || a.effect_target_entity_id == c.entity_id)
                });
                let hot = res.hovered() && drag.is_none() && aimed != Some(false);
                let (ring, label) = match aimed {
                    Some(true) => (Some(if at.contains(pointer) { CREAM } else { HONEY }), None),
                    None if source && aims.is_some() => (Some(CREAM), None),
                    _ if hinted => (Some(SPARK), (w > 80.).then_some("MechaBob")),
                    _ => (None, None),
                };
                let visit = s.alternate && zone == Zone::Tavern;
                let price = zone == Zone::Tavern && (visit || !offer);
                let look = Look {
                    hot,
                    ring,
                    label,
                    dim: (price && c.cost > s.gold) || aimed == Some(false),
                };
                if visit || zone == Zone::Hand && !c.minion() {
                    let mut shown = (*c).clone();
                    if !c.minion() {
                        shown.cost = -1
                    }
                    if let Some(name) = c.name.strip_prefix("Timewarped ").filter(|_| visit) {
                        shown.name = name.into()
                    }
                    self.art.figure(ui, &shown, at, look);
                } else {
                    self.art.figure(ui, c, at, look);
                }
                if scene.gaps.contains_key(&c.entity_id) {
                    ui.painter().text(
                        at.right_top() + vec2(-12., 32.),
                        Align2::CENTER_CENTER,
                        "≈",
                        display(17.),
                        HONEY,
                    );
                }
                // Nearly every minion costs the same, so only the others say so.
                if price && (visit || c.minion() && c.cost != 3) {
                    coin(
                        ui.painter(),
                        at.right_top() + vec2(-w * 0.16, 15.),
                        11.,
                        c.cost,
                    );
                }
                let ready = zone == Zone::Board && scene.uses.contains_key(&c.entity_id);
                if ready {
                    let p = ui.painter();
                    let g = p.layout_no_wrap("Activate".into(), display(13.), INK);
                    let pill = Rect::from_center_size(
                        pos2(at.center().x, at.top() + 5.),
                        g.size() + vec2(14., 2.),
                    );
                    p.rect_filled(pill, 8., HONEY);
                    p.galley(pill.center() - g.size() / 2., g, INK);
                }
                // Reading a card is for a pointer at rest, not for one at work.
                if drag.is_none() && self.table.aiming.is_none() && res.hovered() {
                    let still = ui.input(|i| i.pointer.time_since_last_movement());
                    if still > 0.35 {
                        inspect(&res, &c.card_id);
                    } else {
                        ui.ctx().request_repaint_after(Duration::from_millis(60));
                    }
                }
                if busy {
                    continue;
                }
                if aimed == Some(true) && drag.is_none() {
                    if res.clicked() {
                        target = Some(c.entity_id);
                    }
                    continue;
                }
                if offer {
                    if zone == Zone::Tavern && res.clicked() {
                        act = Some(Act::Pick(c.entity_id));
                    }
                    continue;
                }
                if res.drag_started() {
                    picked_up = Some((c.entity_id, zone));
                }
                if res.double_clicked() {
                    match zone {
                        Zone::Tavern => act = Some(Act::Buy(c.entity_id)),
                        Zone::Hand => {
                            begin = Some(Source::Play(c.entity_id, s.board.len() + 1));
                        }
                        Zone::Board => {}
                    }
                } else if res.clicked() && ready {
                    begin = Some(Source::Activate(c.entity_id));
                }
            }
            if cards.is_empty() {
                let text = match zone {
                    Zone::Tavern => "The shop is empty",
                    Zone::Board => "Drag minions from your hand here",
                    Zone::Hand => "Drag cards from the shop here, or double-click them",
                };
                ui.painter().text(
                    room.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(15.),
                    MUTED,
                );
            }
        }
        self.table_sides(
            ui,
            scene,
            [tavern, board, hand],
            side,
            bob.as_ref(),
            (&mut act, &mut begin),
        );
        // The card in the air.
        if let Some((id, zone)) = drag {
            let released = ui.input(|i| i.pointer.any_released() || !i.pointer.any_down());
            if released {
                self.table.drag = None;
                match zone {
                    Zone::Tavern if pointer.y > tavern.bottom() => act = Some(Act::Buy(id)),
                    Zone::Board if tavern.contains(pointer) => act = Some(Act::Sell(id)),
                    Zone::Board if board.contains(pointer) => {
                        let at = slot(pointer.x, &centers);
                        if s.board.get(at - 1).is_none_or(|c| c.entity_id != id) {
                            act = Some(Act::Move(id, at));
                        }
                    }
                    Zone::Hand if own.contains(pointer) => act = Some(Act::Pass(id)),
                    Zone::Hand if pointer.y < hand.top() => {
                        let minion = s.get(id).is_some_and(Card::minion);
                        if minion {
                            let mech = magnetic(id)
                                .then(|| {
                                    centers.iter().zip(&s.board).position(|(x, c)| {
                                        c.is("MECHANICAL") && (pointer.x - x).abs() < w * 0.3
                                    })
                                })
                                .flatten();
                            let at = mech.map_or_else(|| slot(pointer.x, &centers), |i| i + 1);
                            begin = Some(Source::Play(id, at));
                        } else if let Some(aims) = &aims {
                            // Released on its target, like in the game.
                            let rows = [(tavern, &s.shop), (board, &s.board)];
                            let hit = rows.iter().find_map(|(r, cards)| {
                                let xs = spread(middle(*r), cards.len(), w);
                                cards.iter().zip(xs).find(|(c, x)| {
                                    aims.contains(&c.entity_id)
                                        && Rect::from_min_size(pos2(*x, r.top() + 10.), size)
                                            .contains(pointer)
                                })
                            });
                            if let Some((c, _)) = hit {
                                act = Some(Act::Play(id, c.entity_id, 1));
                            }
                        } else {
                            begin = Some(Source::Play(id, 1));
                        }
                    }
                    _ => {}
                }
            } else if let Some(c) = s.get(id) {
                let art = &mut self.art;
                if aims.is_some() {
                    let p = ui.ctx().layer_painter(egui::LayerId::new(
                        egui::Order::Tooltip,
                        Id::new("table arrow"),
                    ));
                    arrow(&p, start.unwrap_or(hand.center()), pointer, HONEY);
                } else {
                    egui::Area::new(Id::new("table drag"))
                        .order(egui::Order::Tooltip)
                        .fixed_pos(pointer - size / 2.)
                        .interactable(false)
                        .show(ui.ctx(), |ui| {
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            face(ui, art, c, r, true, Some(CREAM), None);
                        });
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                ui.ctx().request_repaint();
            }
        } else if self.table.aiming.is_some() {
            let hero = pos2(board.left() + side / 2., board.center().y);
            let start = start.unwrap_or(hero);
            let p = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                Id::new("table arrow"),
            ));
            arrow(&p, start, pointer, HONEY);
            ui.ctx().request_repaint();
            if ui.input(|i| i.pointer.secondary_clicked()) {
                self.table.aiming = None;
            }
        }
        if picked_up.is_some() && self.table.aiming.is_none() {
            self.table.drag = picked_up;
        }
        self.table_words(ui, scene, hint.as_deref(), &mut act, &mut begin);
        // Everything the player did this frame, in one place.
        let t = &mut self.table;
        t.scene = Some(Box::new(scene.clone()));
        if let Some(id) = target
            && let Some(a) = t.aiming.take()
        {
            t.finish(a.source, a.half, id);
        } else if let Some(act) = act {
            t.act(act);
        } else if let Some(source) = begin {
            t.begin(source, None);
        } else if undo {
            t.order(Order::Undo);
        } else if let Some(turn) = back {
            t.order(Order::Rewind(turn));
        } else if leave {
            t.deal(seed());
        }
        if peek {
            self.table_hints();
        }
        self.table_halves(ui.ctx(), scene);
    }
    /// Buttons beside the cards: the tavern's, the hero's and the partner.
    fn table_sides(
        &mut self,
        ui: &mut Panel,
        scene: &Scene,
        [tavern, board, hand]: [Rect; 3],
        side: f32,
        bob: Option<&Action>,
        (act, begin): (&mut Option<Act>, &mut Option<Source>),
    ) {
        let s = &scene.state;
        let busy = self.table.moving();
        let offer = !s.choices.is_empty();
        let left = |r: Rect| Rect::from_min_size(r.min, vec2(side, r.height())).shrink(8.);
        let right = |r: Rect| {
            Rect::from_min_size(pos2(r.right() - side, r.top()), vec2(side, r.height())).shrink(8.)
        };
        let hinted = |kind: &str| bob.is_some_and(|a| a.kind == kind);
        // Round buttons with their price on a coin, and the name below.
        let round = |ui: &Panel,
                     c: Pos2,
                     r: f32,
                     (sign, name, price): (Sign, &str, Option<i32>),
                     on: bool,
                     kind: &str| {
            let area = Rect::from_center_size(c + vec2(0., 8.), vec2(r * 2.2, r * 2. + 24.));
            let res = ui.interact(area, Id::new(("table button", name)), Sense::click());
            let hot = on && res.hovered();
            knob(ui.painter(), c, r, sign, price, [on, hot, hinted(kind)]);
            // Two names side by side need room. The signs do without.
            if side >= 90. {
                ui.painter().text(
                    pos2(c.x, c.y + r + 13.),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(13.),
                    if on { CREAM } else { MUTED },
                );
            }
            let res = res.on_hover_text(name);
            let res = if on {
                res.on_hover_cursor(egui::CursorIcon::PointingHand)
            } else {
                res
            };
            (res.clicked() && on, res)
        };
        // The tavern.
        let l = left(tavern);
        if let Some(cost) = s.tavern_upgrade_cost {
            let on = !busy && !offer && cost <= s.gold;
            let c = l.center() - vec2(0., 14.);
            let sign = (Sign::Upgrade, "Upgrade", Some(cost));
            if round(ui, c, (l.width() * 0.31).min(33.), sign, on, "LEVEL").0 {
                *act = Some(Act::Level);
            }
            ui.painter().text(
                pos2(c.x, c.y + (l.width() * 0.31).min(33.) + 30.),
                Align2::CENTER_CENTER,
                format!("to tier {}", s.tavern_tier + 1),
                FontId::proportional(13.),
                MUTED,
            );
        } else {
            tier(ui.painter(), l.center() - vec2(0., 10.), 20., s.tavern_tier);
            ui.painter().text(
                l.center() + vec2(0., 28.),
                Align2::CENTER_CENTER,
                "Top tier",
                FontId::proportional(13.),
                MUTED,
            );
        }
        let r = right(tavern);
        let price = planner::refresh_price(s);
        let on = !busy && !offer;
        let size = (r.width() * 0.21).clamp(17., 24.);
        let spread = r.width() * 0.26;
        let c = r.center() - vec2(0., 8.);
        let sign = (Sign::Refresh, "Refresh", Some(price));
        if round(
            ui,
            c - vec2(spread, 0.),
            size,
            sign,
            on && price <= s.gold,
            "ROLL",
        )
        .0
        {
            *act = Some(Act::Roll);
        }
        let name = if scene.frozen { "Unfreeze" } else { "Freeze" };
        let sign = (Sign::Freeze, name, None);
        if round(ui, c + vec2(spread, 0.), size, sign, on, "FREEZE").0 {
            *act = Some(Act::Freeze);
        }
        // The hero, with a button for each power beside the portrait.
        let l = left(board);
        let powers = scene.powers.len().max(1) as f32;
        let tall = (l.height() * 0.40).min(l.width() * 0.44);
        let at = pos2(l.left() + tall * 0.80 + 2., l.center().y);
        let id = s.hero_card_id.as_deref().unwrap_or_default();
        self.art.medal(ui, id, at, vec2(tall * 0.8, tall), true);
        gem(
            ui.painter(),
            at + vec2(0., tall * 0.94),
            (tall * 0.27).max(10.),
            s.hp(),
            HEALTH,
        );
        for (n, power) in scene.powers.iter().enumerate() {
            let step = (l.height() / powers).min(66.);
            let size = (l.right() - at.x - tall * 0.8)
                .min(step * 0.6)
                .clamp(26., 40.)
                / 2.;
            let c = pos2(
                l.right() - size - 1.,
                l.center().y + (n as f32 - (powers - 1.) / 2.) * step - 5.,
            );
            let on = !busy && !offer && !power.aims.is_empty();
            // The advisor only knows the hero's own power.
            let hint = n == 0 && hinted("POWER");
            let area = Rect::from_center_size(c, vec2(size * 2.2, size * 2.2 + 14.));
            let res = ui.interact(area, Id::new(("table power", n)), Sense::click());
            let hot = on && res.hovered();
            knob(ui.painter(), c, size, Sign::Power, None, [on, hot, hint]);
            ui.painter().text(
                pos2(c.x, c.y + size + 9.),
                Align2::CENTER_CENTER,
                &power.state,
                FontId::proportional(12.),
                if on { HONEY } else { MUTED },
            );
            let res = res.on_hover_text(&power.card.name);
            inspect(&res, &power.card.card_id);
            if on
                && res
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                *begin = Some(Source::Power(n));
            }
        }
        // The end of the turn is the one large button.
        let r = right(board);
        let r = Rect::from_center_size(r.center(), vec2(r.width(), 58.));
        let res = ui.interact(r, Id::new("table end"), Sense::click());
        let p = ui.painter();
        let fighting = self.table.fighting;
        if busy {
            p.rect_filled(r, 7., LIFT);
            p.rect_stroke(r, 7., Stroke::new(1.3_f32, EDGE_LINE), StrokeKind::Inside);
        } else {
            let hot = ui.ctx().animate_bool(res.id, res.hovered());
            plate(p, r, hot, res.is_pointer_button_down_on());
        }
        if hinted("END_TURN") {
            p.rect_stroke(
                r.expand(2.),
                8.,
                Stroke::new(3.0_f32, SPARK),
                StrokeKind::Outside,
            );
        }
        let ink = if busy { MUTED } else { INK };
        p.text(
            r.center() - vec2(0., if fighting { 0. } else { 8. }),
            Align2::CENTER_CENTER,
            if fighting { "Fighting…" } else { "End turn" },
            display(17.5),
            ink,
        );
        if !fighting {
            p.text(
                r.center() + vec2(0., 13.),
                Align2::CENTER_CENTER,
                "Enter",
                FontId::proportional(12.5),
                ink,
            );
        }
        if !busy
            && res
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            self.table.scene = Some(Box::new(scene.clone()));
            self.table.order(Order::End);
        }
        // Gold as coins, because a glance has to be enough.
        let l = left(hand);
        let (unit, color) = if s.alternate {
            ("Chronum", AQUA)
        } else {
            ("gold", HONEY)
        };
        let p = ui.painter();
        p.text(
            pos2(l.center().x, l.top() + 16.),
            Align2::CENTER_CENTER,
            format!("{} {unit}", s.gold),
            display(19.),
            color,
        );
        if s.alternate {
            p.text(
                pos2(l.center().x, l.top() + 66.),
                Align2::CENTER_CENTER,
                format!("then {} gold", scene.wallet),
                FontId::proportional(13.),
                HONEY,
            );
        }
        for i in 0..s.gold.clamp(0, 20) {
            let at = pos2(
                l.center().x + ((i % 5) as f32 - 2.) * 16.,
                l.top() + 42. + (i / 5) as f32 * 17.,
            );
            let [edge, face, shine] = if s.alternate {
                [(20, 62, 52), (92, 200, 166), (190, 255, 232)]
            } else {
                [(62, 34, 12), (226, 160, 46), (255, 224, 138)]
            }
            .map(|(r, g, b)| Color::from_rgb(r, g, b));
            p.circle_filled(at + vec2(0., 1.2), 7.4, edge);
            p.circle_filled(at, 6.4, face);
            p.circle_stroke(at, 4.6, Stroke::new(1.1_f32, shine));
        }
        // The partner's board, and a place to drop a card for them.
        let r = right(hand);
        let passing = self.table.drag.is_some_and(|d| d.1 == Zone::Hand);
        let p = ui.painter();
        if passing {
            p.rect_filled(r, 9., HONEY.gamma_multiply(0.12));
            p.rect_stroke(r, 9., Stroke::new(1.6_f32, HONEY), StrokeKind::Inside);
        }
        p.text(
            pos2(r.center().x, r.top() + 16.),
            Align2::CENTER_CENTER,
            if !passing {
                "Partner"
            } else if scene.passes_free {
                "Pass, free"
            } else {
                "Pass for 1g"
            },
            display(15.5),
            if passing { HONEY } else { CREAM },
        );
        let cell = ((r.width() - 4.) / 4.).min((r.height() - 34.) / 2.4);
        for (i, c) in scene.partner.iter().enumerate() {
            let at = pos2(
                r.center().x + ((i % 4) as f32 - 1.5) * cell,
                r.top() + 32. + cell * 0.6 + (i / 4) as f32 * cell * 1.22,
            );
            self.art
                .medal(ui, &c.card_id, at, vec2(cell * 0.43, cell * 0.54), c.golden);
        }
        let art = &mut self.art;
        let res = ui.interact(r, Id::new("table partner"), Sense::hover());
        if !passing {
            res.on_hover_ui(|ui| {
                ui.set_max_width(620.);
                ui.label(Text::new("Your partner's board").color(CREAM));
                art.row(ui, "", "", &scene.partner, |_| None);
                ui.small("The partner plays before you and again when you end the turn. Drag a card from your hand here to pass it.");
            });
        }
    }
    /// One line under the table: what MechaBob thinks, or how this works.
    fn table_words(
        &mut self,
        ui: &mut Panel,
        scene: &Scene,
        hint: Option<&[Action]>,
        act: &mut Option<Act>,
        begin: &mut Option<Source>,
    ) {
        ui.add_space(2.);
        if self.table.aiming.is_some() {
            styled(
                ui,
                "Choose a target. Esc or right-click cancels.",
                16.,
                HONEY,
            );
        } else if !scene.state.choices.is_empty() && hint.is_none() {
            let text = if scene.state.alternate {
                "The Timewarped Tavern is open. Chronum you do not spend is lost, then the normal Tavern opens."
            } else {
                "Pick one of the cards above."
            };
            styled(ui, text, 16., HONEY);
        } else if self.table.hints {
            match hint {
                None => {
                    ui.horizontal(|ui| {
                        head(ui, Mood::Think, 20.);
                        ui.label(Text::new("Thinking…").color(MUTED));
                    });
                }
                Some(plan) => {
                    if let Some(a) = plan.first() {
                        let todo = follow(a, scene);
                        ui.horizontal(|ui| {
                            head(ui, Mood::Ready, 20.);
                            if todo.is_some()
                                && ui
                                    .add_enabled(!self.table.moving(), primary("Do it"))
                                    .clicked()
                            {
                                match todo {
                                    // It may still need a half or a target.
                                    Some(Act::Play(id, 0, at)) => {
                                        *begin = Some(Source::Play(id, at));
                                    }
                                    other => *act = other,
                                }
                            }
                            styled(ui, &a.text, 18., SPARK);
                        });
                        rich(ui, &a.detail);
                    }
                    if self.settings.second
                        && let Some(second) =
                            self.second(ui.ctx(), &scene.state, &scene.partner, plan)
                    {
                        second_ui(ui, &second);
                    }
                }
            }
        } else {
            ui.small("Drag to buy, play, sell, pass and reorder, or double-click. Mechs attach when you drop them on a Mech.");
        }
        let s = &scene.state;
        let known = |id: &i32| s.get(*id).map(|c| c.name.as_str());
        let mut gaps = scene
            .gaps
            .iter()
            .filter_map(|(id, text)| Some((known(id)?, text)))
            .collect::<Vec<_>>();
        gaps.sort();
        gaps.dedup();
        for (name, text) in gaps {
            let line = format!("≈ {name} · not played here: {text}");
            styled(ui, line, 13.5, MUTED);
        }
        // What a glance around the table would tell, when there is room for it.
        if ui.ctx().screen_rect().height() < 780. {
            return;
        }
        ui.add_space(4.);
        let next = scene.rivals.iter().position(|t| t.next);
        let met = scene
            .record
            .iter()
            .rev()
            .find(|f| Some(f.enemy) == next && !f.ghost);
        if let Some(f) = met {
            for (i, b) in f.theirs.iter().enumerate() {
                let note = ["1st", "2nd"][i];
                self.art
                    .row(ui, "Next", &format!("{note}, turn {}", f.turn), b, |_| None);
            }
        } else {
            self.art.row(ui, "Partner", "", &scene.partner, |_| None);
        }
    }
    /// Which half of a Choose One card.
    fn table_halves(&mut self, ctx: &egui::Context, scene: &Scene) {
        let Some(source) = self.table.halves else {
            return;
        };
        let (Source::Play(id, _) | Source::Activate(id)) = source else {
            return;
        };
        let Some(uses) = scene.uses.get(&id) else {
            self.table.halves = None;
            return;
        };
        let mut picked = None;
        let modal = egui::Modal::new(Id::new("choose one"))
            .frame(shell::window_frame())
            .show(ctx, |ui| {
                ui.set_width(460.);
                heading(ui, "Choose one");
                ui.columns(uses.len(), |cols| {
                    for (i, (ui, u)) in cols.iter_mut().zip(uses).enumerate() {
                        if choice(ui, false, &u.name, "") {
                            picked = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = picked {
            self.table.halves = None;
            self.table.begin(source, Some(i));
        } else if modal.should_close() {
            self.table.halves = None;
        }
    }
    /// What the fight says about the turn before it.
    fn table_report(&mut self, ctx: &egui::Context, scene: &Scene) {
        let Some(f) = &scene.last else {
            self.table.report = false;
            return;
        };
        let (mut next, mut again) = (false, false);
        let modal = egui::Modal::new(Id::new("fight"))
            .frame(shell::window_frame())
            .show(ctx, |ui| {
                let screen = ui.ctx().screen_rect();
                ui.set_width(820_f32.min(screen.width() - 60.));
                let (word, color) = outcome(f.won);
                ui.horizontal(|ui| {
                    head(ui, f.won.map_or(Mood::Ready, Mood::about), 25.);
                    ui.label(
                        Text::new(format!("You {} turn {}", word.to_lowercase(), f.turn))
                            .font(display(30.))
                            .color(color),
                    );
                    let hurt = match f.won {
                        Some(true) => format!("{} damage dealt", f.damage),
                        Some(false) => format!("{} damage taken", f.damage),
                        None => "No damage".into(),
                    };
                    ui.label(Text::new(hurt).color(MUTED));
                });
                let [w, _, l] = f.odds;
                let luck = match f.won {
                    Some(true) if w < 35 => "A lucky win. These boards usually lose.",
                    Some(true) if w > 85 => {
                        "A safe win. There may have been room to upgrade the tavern."
                    }
                    Some(false) if l < 35 => "Bad luck. These boards usually do better.",
                    Some(false) if l > 75 => {
                        "They were stronger. Could this turn have gone another way?"
                    }
                    None if w < l => "Better than expected. They were a little stronger.",
                    None => "A little unlucky. You were the stronger side.",
                    _ => "It could have gone either way.",
                };
                ui.label(luck);
                ui.add_space(4.);
                odds_bar(ui, f.odds);
                ui.add_space(8.);
                egui::ScrollArea::vertical()
                    .max_height((screen.height() - 290.).max(160.))
                    .min_scrolled_height((screen.height() - 290.).clamp(160., 540.))
                    .show(ui, |ui| {
                        let enemy = if f.ghost { "Ghost" } else { "Enemy" };
                        let order = if f.first { [0, 1] } else { [1, 0] };
                        let [a, b] = order.map(|i| (["You", "Partner"][i], &f.mine[i]));
                        self.art.rows(
                            ui,
                            &[
                                (enemy, "first", &f.theirs[0]),
                                (enemy, "second", &f.theirs[1]),
                                (a.0, "first", a.1),
                                (b.0, "second", b.1),
                            ],
                            98.,
                            |_| None,
                        );
                    });
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    next = ui
                        .add(primary("Next turn"))
                        .on_hover_text("Enter")
                        .clicked();
                    again = ui
                        .button(format!("Try turn {} again", f.turn))
                        .on_hover_text("Same shop, same luck")
                        .clicked();
                });
            });
        if again {
            self.table.report = false;
            self.table.scene = Some(Box::new(scene.clone()));
            self.table.order(Order::Rewind(f.turn));
        } else if next || modal.should_close() {
            self.table.report = false;
        }
    }
    /// The finished game, and every turn as a way back in.
    fn table_over(&mut self, ui: &mut Panel, scene: &Scene) {
        let place = scene.place.unwrap_or(0);
        let mut again = false;
        self.table_rivals(ui, scene);
        ui.scope(|ui| {
            ui.add_space(8.);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(200., 128.), Sense::hover());
                let mood = Mood::finish(place as i32, true);
                bob(ui.painter(), mood, r.center_bottom(), 128.);
                ui.label(
                    Text::new(format!("You finished {}", ordinal(place as i32)))
                        .font(display(38.))
                        .color(if place == 1 { AQUA } else { CREAM }),
                );
                let won = scene.record.iter().filter(|f| f.won == Some(true)).count();
                ui.label(
                    Text::new(format!("{won} of {} fights won", scene.record.len())).color(MUTED),
                );
                ui.add_space(8.);
                again = ui
                    .add(primary("New game").min_size(vec2(180., 40.)))
                    .clicked();
            });
            ui.add_space(8.);
        });
        let curve = scene
            .record
            .iter()
            .map(|f| Fight {
                turn: f.turn,
                odds: Some(f.odds),
                result: match f.won {
                    Some(true) => "Win",
                    Some(false) => "Loss",
                    None => "Tie",
                }
                .into(),
            })
            .collect::<Vec<_>>();
        if let Some(turn) = progress::odds_chart(ui, &curve, 0, false) {
            self.table.scene = Some(Box::new(scene.clone()));
            self.table.order(Order::Rewind(turn));
        }
        ui.small("Chance to win each fight. Select a turn to play on from there.");
        if let Some(f) = scene.record.last()
            && ui.ctx().screen_rect().height() > 780.
        {
            ui.add_space(8.);
            heading(ui, "Final boards");
            let boards = [("You", "", &f.mine[0][..]), ("Partner", "", &f.mine[1][..])];
            self.art.rows(ui, &boards, 98., |_| None);
        }
        if again {
            self.table.deal(seed());
        }
    }
    /// Offline previews can ask for every state of this page.
    fn table_preview(&mut self) {
        let t = &mut self.table;
        if self.shot.is_none() || t.busy() {
            return;
        }
        let want = env::var("BOBAI_TEST_TABLE").unwrap_or_default();
        if want.is_empty() || t.tested {
            return;
        }
        if t.scene.is_none() {
            if let Some(h) = t.heroes.get(1) {
                let ask = Ask::Start(t.seed, h.index, t.skill);
                t.send(ask);
            }
            return;
        }
        t.tested = true;
        match want.as_str() {
            "start" => {}
            "over" => t.send(Ask::Auto(40)),
            "report" => {
                t.send(Ask::Auto(6));
                t.fighting = true;
                t.send(Ask::Order(Order::End));
            }
            "visit" => {
                t.send(Ask::Auto(6));
                t.send(Ask::Order(Order::Rewind(6)));
            }
            _ => {
                t.hints = want == "hint";
                t.send(Ask::Auto(7));
                // Leave the seventh turn as it began.
                t.send(Ask::Order(Order::Rewind(7)));
            }
        }
    }
}
