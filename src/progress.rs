//! Session recap, fight odds, lessons, setup notices and the Duos Link page.
use super::*;
use egui::{Align2, FontId, Rect, Sense, Stroke, pos2};
use mechabob::{
    insights::{self, Fight, Report, Session},
    link, setup,
};

/// Everything here is optional context around the main pages.
pub(super) struct Progress {
    session: Session,
    report: Option<Report>,
    curves: HashMap<usize, Vec<Fight>>,
    job: Option<(usize, mpsc::Receiver<Vec<Fight>>)>,
    pub(super) duos_only: bool,
    pub(super) logging: Option<bool>,
    update: Option<String>,
    link: link::Config,
    checked: Instant,
    link_status: Option<String>,
    address: Option<String>,
}
impl Progress {
    pub(super) fn new(root: &Path, games: &[Finish]) -> Self {
        Self {
            session: Session::load(root),
            report: Report::load(root),
            curves: HashMap::new(),
            job: None,
            duos_only: insights::duos_only(games),
            logging: setup::ready(),
            update: setup::available(root),
            link: link::Config::load(root),
            checked: Instant::now(),
            link_status: link::status(root),
            address: link::local_address(),
        }
    }
    pub(super) fn reload(&mut self, root: &Path, games: &[Finish]) {
        self.report = Report::load(root);
        self.duos_only = insights::duos_only(games);
        self.curves.clear();
        self.job = None;
    }
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }
    /// Files change outside this process, but not often enough to read each frame.
    pub(super) fn poll(&mut self, root: &Path) {
        if self.checked.elapsed() > Duration::from_secs(2) {
            self.checked = Instant::now();
            self.logging = setup::ready();
            self.update = setup::available(root);
            self.link_status = link::status(root);
        }
        if let Some((game, rx)) = &self.job {
            match rx.try_recv() {
                Ok(curve) => {
                    self.curves.insert(*game, curve);
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.curves.insert(*game, vec![]);
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    fn curve(&mut self, game: usize, tape: &Tape, cat: &Arc<Catalog>) -> Option<&Vec<Fight>> {
        if !self.curves.contains_key(&game) && self.job.is_none() {
            let (tx, rx) = mpsc::channel();
            let (tape, cat) = (tape.clone(), cat.clone());
            thread::spawn(move || {
                let _ = tx.send(insights::odds_curve(&tape, &cat));
            });
            self.job = Some((game, rx));
        }
        self.curves.get(&game)
    }
    /// Every fight in the match: simulated chance above, what happened below.
    /// Selecting a column opens that turn.
    pub(super) fn turns(
        &mut self,
        ui: &mut Panel,
        game: usize,
        tape: &Tape,
        cat: &Arc<Catalog>,
        step: &mut usize,
    ) {
        if tape.fights.is_empty() {
            return;
        }
        let curve = self.curve(game, tape, cat).cloned();
        let waiting = curve.is_none();
        // Results show at once. The chances follow when the simulation ends.
        let curve = curve.unwrap_or_else(|| {
            tape.fights
                .iter()
                .map(|(turn, result)| Fight {
                    turn: *turn,
                    result: result.clone(),
                    odds: None,
                })
                .collect()
        });
        let current = tape.steps.get(*step).map_or(0, |s| s.state.turn);
        if let Some(turn) = odds_chart(ui, &curve, current, waiting)
            && let Some(n) = tape.steps.iter().position(|s| s.state.turn == turn)
        {
            *step = n;
        }
    }
    /// How lucky the open match was, once its fights are simulated.
    pub(super) fn luck(&self, game: usize) -> Option<String> {
        insights::luck(self.curves.get(&game)?).map(|l| l.summary())
    }
}
/// The chance to win every fight and how it ended. Returns the selected turn.
pub(super) fn odds_chart(
    ui: &mut Panel,
    curve: &[Fight],
    current: i32,
    waiting: bool,
) -> Option<i32> {
    let known = curve.iter().any(|f| f.odds.is_some());
    let height = if known || waiting { 128. } else { 46. };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    let chart = Rect::from_min_max(r.min + vec2(44., 12.), r.max - vec2(0., 44.));
    let y = |v: f32| chart.bottom() - chart.height() * v / 100.;
    let gap = chart.width() / curve.len() as f32;
    let x = |i: usize| chart.left() + (i as f32 + 0.5) * gap;
    let mut picked = None;
    let mut hits = vec![];
    for (i, f) in curve.iter().enumerate() {
        let cell = Rect::from_min_max(
            pos2(x(i) - gap / 2. + 1., r.top() + 4.),
            pos2(x(i) + gap / 2. - 1., r.bottom() - 4.),
        );
        let hit = ui
            .interact(cell, ui.id().with(("fight", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if f.turn == current || hit.hovered() {
            p.rect_filled(cell, 7., if f.turn == current { LIFT } else { SURFACE });
        }
        hits.push(hit);
    }
    if known {
        for v in [0., 50., 100.] {
            p.line_segment(
                [pos2(chart.left(), y(v)), pos2(chart.right(), y(v))],
                Stroke::new(1.0_f32, EDGE_LINE),
            );
            p.text(
                pos2(chart.left() - 9., y(v)),
                Align2::RIGHT_CENTER,
                format!("{v}%"),
                FontId::proportional(12.5),
                MUTED,
            );
        }
    } else if waiting {
        p.text(
            chart.center(),
            Align2::CENTER_CENTER,
            "Simulating each fight…",
            FontId::proportional(14.5),
            MUTED,
        );
    }
    // Unknown odds leave a break in the line.
    for (i, pair) in curve.windows(2).enumerate() {
        if let (Some(a), Some(b)) = (pair[0].odds, pair[1].odds) {
            p.line_segment(
                [pos2(x(i), y(a[0] as f32)), pos2(x(i + 1), y(b[0] as f32))],
                Stroke::new(2.0_f32, MUTED),
            );
        }
    }
    for (i, (f, hit)) in curve.iter().zip(hits).enumerate() {
        let col = match f.result.as_str() {
            "Win" => AQUA,
            "Loss" => ROSE,
            _ => MUTED,
        };
        if let Some([w, ..]) = f.odds {
            let at = pos2(x(i), y(w as f32));
            p.circle_filled(at, 7.5, if f.turn == current { LIFT } else { INK });
            // Shape carries the result as well as color.
            match f.result.as_str() {
                "Win" => {
                    p.circle_filled(at, 5., col);
                }
                "Loss" => {
                    p.circle_stroke(at, 4.5, Stroke::new(2.0_f32, col));
                }
                _ => {
                    p.rect_filled(Rect::from_center_size(at, vec2(8., 8.)), 1., col);
                }
            }
        }
        p.text(
            pos2(x(i), r.bottom() - 30.),
            Align2::CENTER_CENTER,
            f.turn,
            display(15.),
            CREAM,
        );
        let font = FontId::proportional(12.5);
        let room = p
            .layout_no_wrap(f.result.clone(), font.clone(), col)
            .size()
            .x
            < gap - 4.;
        let short = if matches!(f.result.as_str(), "Win" | "Loss" | "Tie") {
            &f.result[..1]
        } else {
            "–"
        };
        p.text(
            pos2(x(i), r.bottom() - 14.),
            Align2::CENTER_CENTER,
            if room { f.result.as_str() } else { short },
            font,
            col,
        );
        let text = f.odds.map_or_else(
            || {
                if waiting {
                    "Simulating…".to_owned()
                } else {
                    "No complete boards to simulate".to_owned()
                }
            },
            |[w, t, l]| format!("Simulated: win {w}% · tie {t}% · loss {l}%"),
        );
        if hit
            .on_hover_text(format!("Turn {} · {}\n{text}", f.turn, f.result))
            .clicked()
        {
            picked = Some(f.turn);
        }
    }
    p.text(
        pos2(r.left(), r.bottom() - 30.),
        Align2::LEFT_CENTER,
        "Turn",
        FontId::proportional(12.5),
        MUTED,
    );
    picked
}
/// A collapsed section that offline previews can open.
pub(super) fn section(ui: &mut Panel, title: &str, add: impl FnOnce(&mut Panel)) {
    egui::CollapsingHeader::new(title)
        .default_open(env::var_os("BOBAI_TEST_OPEN").is_some())
        .show(ui, add);
}
pub(super) fn record_name(g: &Finish) -> String {
    format!("{} · #{} {}", g.start, g.place, g.hero)
}
impl Desk {
    pub(super) fn hide_solo(&self) -> bool {
        self.settings.hide_solo.unwrap_or(self.progress.duos_only)
    }
    /// Problems worth fixing before the next game.
    pub(super) fn notices(&mut self, ui: &mut Panel) {
        if self.progress.logging == Some(false) {
            box_ui(ui, |ui| {
                heading(ui, "Hearthstone logging is off");
                ui.label(
                    "MechaBob reads the game's Power log. Turn it on, then restart Hearthstone.",
                );
                ui.small("This changes only the Power section of log.config and keeps a backup beside it.");
                if ui.add(primary("Turn on logging")).clicked() {
                    let result = setup::log_config()
                        .context("Hearthstone settings folder not found")
                        .and_then(|p| setup::enable(&p));
                    self.status = match result {
                        Ok(()) => "Logging is on. Restart Hearthstone to apply it.".into(),
                        Err(e) => e.to_string(),
                    };
                    self.progress.logging = setup::ready();
                }
            });
        }
        if let Some(tag) = &self.progress.update {
            box_ui(ui, |ui| {
                bar_wrapped(ui, |ui| {
                    styled(ui, format!("MechaBob {tag} is available"), 17., CREAM);
                    ui.hyperlink_to("Open the download page", setup::RELEASES);
                    ui.small(format!("You have v{}", env!("CARGO_PKG_VERSION")));
                });
            });
        }
    }
    pub(super) fn open_step(&mut self, game: usize, step: usize) {
        self.game = game;
        self.step = step;
        self.show_move = false;
        self.page = REPLAY;
    }
    pub(super) fn session(&mut self, ui: &mut Panel) {
        if self.games.is_empty() {
            return;
        }
        let games = self.progress.session.games(&self.games).to_vec();
        let mut save = false;
        ui.scope(|ui| {
            bar(ui, |ui| {
                heading(ui, "This session");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Start new session")
                        .on_hover_text("Counts games from now on. Your match history stays.")
                        .clicked()
                    {
                        let s = &mut self.progress.session;
                        s.after = self.games.first().map(|g| g.start.clone());
                        for r in s.ratings.values_mut() {
                            r[0] = r[1];
                        }
                        save = true;
                    }
                });
            });
            if games.is_empty() {
                ui.label("No games since you started this session.");
            }
            let hide = self.hide_solo();
            for mode in ["duos", "solo"] {
                let recap = Session::recap(&games, mode);
                if recap.is_none() && (mode == "solo" && hide || mode == "duos" && !hide) {
                    continue;
                }
                if let Some(r) = recap {
                    metrics(
                        ui,
                        &[
                            (
                                if mode == "duos" { "Duos" } else { "Solo" },
                                r.games.to_string(),
                            ),
                            ("Wins", r.wins.to_string()),
                            (
                                if mode == "duos" { "Top 2" } else { "Top 4" },
                                r.top.to_string(),
                            ),
                            ("Avg. place", format!("{:.2}", r.average)),
                        ],
                    );
                }
                let rating = self
                    .progress
                    .session
                    .ratings
                    .get(mode)
                    .copied()
                    .unwrap_or_default();
                let mut next = rating;
                bar_wrapped(ui, |ui| {
                    ui.label(format!(
                        "{} rating",
                        if mode == "duos" { "Duos" } else { "Solo" }
                    ))
                    .on_hover_text(
                        "Typed by hand. Hearthstone's log does not include your rating.",
                    );
                    for (v, label) in next.iter_mut().zip(["Start  ", "Now  "]) {
                        ui.add(egui::DragValue::new(v).range(0..=99_999).prefix(label));
                    }
                    if next[0] > 0 && next[1] > 0 {
                        let gain = next[1] - next[0];
                        styled(
                            ui,
                            format!("{gain:+}"),
                            17.,
                            if gain < 0 { ROSE } else { AQUA },
                        );
                    }
                });
                if next != rating {
                    self.progress.session.ratings.insert(mode.into(), next);
                    save = true;
                }
            }
            if !games.is_empty() {
                section(ui, "Final boards", |ui| {
                    for g in &games {
                        let board = self
                            .records
                            .iter()
                            .find(|(name, _)| *name == record_name(g))
                            .and_then(|(_, t)| insights::final_board(t));
                        let (r, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
                        let size = ((r.width() * 0.62) / 7.).min(46.).floor();
                        let boards = 7. * size;
                        let font = FontId::proportional(15.);
                        ui.painter().text(
                            r.left_center(),
                            Align2::LEFT_CENTER,
                            fit(
                                ui,
                                &format!("{}  {}", ordinal(g.place), g.hero),
                                font.clone(),
                                r.width() - boards - 10.,
                            ),
                            font,
                            CREAM,
                        );
                        if let Some(b) = board {
                            let at = pos2(r.right() - boards, r.center().y - size * 0.54);
                            self.art.lineup(ui, b, at, size, ui.id().with(&g.start));
                        }
                    }
                });
            }
        });
        if save && let Err(e) = self.progress.session.save(&self.root) {
            self.status = e.to_string();
        }
    }
    pub(super) fn lesson(&mut self, ui: &mut Panel) {
        let Some(l) = self.profile.lesson.clone() else {
            return;
        };
        let mut open = false;
        paper(ui, |ui| {
            ui.horizontal(|ui| {
                head(ui, Mood::Think, 27.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.label("One thing from your last game");
                    ui.label(Text::new(&l.title).font(display(25.)));
                });
            });
            ui.label(&l.detail);
            bar_wrapped(ui, |ui| {
                open = l.step.is_some() && ui.button("Show me").clicked();
                ui.small("The overlay repeats this when your next game starts.");
            });
        });
        if open && let Some(step) = l.step {
            self.open_step(0, step);
        }
    }
    pub(super) fn who_was_right(&mut self, ui: &mut Panel) {
        ui.small("Compares turns where you went against MechaBob's advice with similar turns where you didn't. It shows a pattern in your games. It cannot prove which choice was better.");
        if ui.button("Check my games").clicked() {
            self.job("insights");
        }
        let mut open = None;
        if let Some(r) = &self.progress.report {
            rich(ui, r.summary());
            for g in r.groups.iter().filter(|g| g.turns > 0).take(10) {
                group(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        styled(ui, g.title(), 17., CREAM);
                        styled(
                            ui,
                            &g.verdict,
                            15.,
                            match g.verdict.as_str() {
                                "Your choice came out ahead" => AQUA,
                                "MechaBob's advice came out ahead" => CREAM,
                                _ => MUTED,
                            },
                        );
                    });
                    rich(ui, g.detail());
                    ui.horizontal_wrapped(|ui| {
                        for e in &g.examples {
                            if let Some(i) = self.records.iter().position(|(n, _)| *n == e.game)
                                && ui
                                    .button(format!("Turn {}", e.turn))
                                    .on_hover_text(&e.game)
                                    .clicked()
                            {
                                open = Some((i, e.step));
                            }
                        }
                    });
                });
            }
        }
        if let Some((game, step)) = open {
            self.open_step(game, step);
        }
    }
    pub(super) fn duos_link(&mut self, ui: &mut Panel) {
        let saved = link::Config::load(&self.root);
        self.pair(ui, saved.mode);
        let total = ui.available_width();
        let gap = 40.;
        let wide = total > 760.;
        let width = if wide { (total - gap) / 2. } else { total };
        let layout = if wide {
            egui::Layout::left_to_right(egui::Align::Min)
        } else {
            egui::Layout::top_down(egui::Align::Min)
        };
        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                ui.set_width(width);
                self.connection(ui, saved);
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                ui.set_width(width);
                heading(ui, "What your partner receives");
                ui.label("Your turn, hero, board, hand, gold, tier, build and MechaBob's next suggestion. Only during recruitment in Duos.");
                ui.label("No account name, match history or log text. Data goes directly between your two computers and is encrypted with the code. MechaBob has no server.");
                ui.small("Anyone with the code who can reach your computer can connect. Make a new code when you change partners. MechaBob also connects to BobAI v0.43 or later.");
            });
        });
    }
    /// You and your partner, and whether the chain between you holds.
    fn pair(&mut self, ui: &mut Panel, mode: link::Mode) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 212.), Sense::hover());
        mat(ui.painter(), r);
        let hero = |name: &str| {
            let d = self.cat.cards.values();
            d.filter(|d| d.is_hero && d.name == name)
                .map(|d| d.card_id.clone())
                .min()
        };
        let last = self.records.iter().find_map(|(_, t)| {
            let me = t.steps.iter().rev().find(|s| s.state.mode == "duos")?;
            let mut ally = t.teams.values().rev().map(|b| b[1].hero.as_str());
            Some((me.state.hero_card_id.clone(), ally.find_map(hero)))
        });
        let (me, ally) = last.unwrap_or_default();
        let joined = self.progress.link_status.as_deref() == Some("Connected");
        let middle = r.center() - vec2(0., 24.);
        let apart = (r.width() * 0.25).clamp(130., 250.);
        let p = ui.painter();
        // Links lie flat and on edge in turn. Off, the middle ones are missing.
        let color = match (mode, joined) {
            (link::Mode::Off, _) => IRON[1],
            (_, true) => AQUA,
            _ => HONEY,
        };
        if joined {
            glow(p, middle, vec2(apart * 1.2, 60.), AQUA.gamma_multiply(0.3));
        }
        let step = 19.;
        let n = ((apart - 50.) / step) as i32;
        for i in -n..=n {
            if mode == link::Mode::Off && i.abs() <= 1 {
                continue;
            }
            let c = middle + vec2(i as f32 * step, 0.);
            let size = if i % 2 == 0 {
                vec2(28., 16.)
            } else {
                vec2(20., 6.)
            };
            let link = Rect::from_center_size(c, size);
            let round = size.y / 2.;
            for (down, wide, tone) in [
                (2., 5.5_f32, Color::from_black_alpha(120)),
                (0., 4., color.lerp_to_gamma(INK, 0.35)),
                (-0.8, 1.6, color),
            ] {
                p.rect_stroke(
                    link.translate(vec2(0., down)),
                    round,
                    Stroke::new(wide, tone),
                    egui::StrokeKind::Middle,
                );
            }
        }
        for (side, id, name) in [(-1., me, "You"), (1., ally, "Your partner")] {
            let c = middle + vec2(side * apart, 0.);
            let id = id.unwrap_or_default();
            if !self.art.medal(ui, &id, c, vec2(47., 57.), joined) {
                let p = ui.painter();
                p.text(c, Align2::CENTER_CENTER, "?", display(38.), MUTED);
            }
            ui.painter().text(
                c + vec2(0., 74.),
                Align2::CENTER_CENTER,
                name,
                display(17.),
                CREAM,
            );
        }
        let state = match (mode, joined) {
            (link::Mode::Off, _) => "Not linked",
            (_, true) => "Linked",
            _ => "Waiting for your partner",
        };
        ui.painter().text(
            middle + vec2(0., 74.),
            Align2::CENTER_CENTER,
            state,
            display(17.),
            if mode == link::Mode::Off {
                MUTED
            } else {
                color
            },
        );
        ui.add_space(12.);
        ui.label("See your partner's hand, gold and plan while you both shop. MechaBob uses them for pass advice.");
        ui.add_space(12.);
    }
    fn connection(&mut self, ui: &mut Panel, saved: link::Config) {
        use link::Mode;
        let cfg = &mut self.progress.link;
        ui.scope(|ui| {
            heading(ui, "Connection");
            ui.horizontal_wrapped(|ui| {
                for (mode, name) in [
                    (Mode::Off, "Off"),
                    (Mode::Host, "Host"),
                    (Mode::Join, "Join"),
                ] {
                    ui.selectable_value(&mut cfg.mode, mode, name);
                }
            });
            match cfg.mode {
                Mode::Off => {
                    ui.label("One partner hosts and sends the code and address. The other joins.");
                }
                Mode::Host => {
                    if cfg.code.is_empty() {
                        match link::new_code() {
                            Ok(code) => cfg.code = code,
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    bar_wrapped(ui, |ui| {
                        ui.label("Code");
                        styled(ui, &cfg.code, 19., CREAM);
                        if ui.button("Copy code").clicked() {
                            ui.ctx().copy_text(cfg.code.clone());
                        }
                        if ui.button("New code").clicked() {
                            cfg.code = link::new_code().unwrap_or_default();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Address on your network");
                        styled(
                            ui,
                            self.progress.address.as_deref().unwrap_or("Not found"),
                            17.,
                            CREAM,
                        );
                    });
                    ui.small(format!(
                        "Your partner needs to reach TCP port {}. The same home network or a shared VPN such as Tailscale works. Otherwise forward the port on your router. Windows may ask to allow MechaBob through the firewall.",
                        link::PORT
                    ));
                }
                Mode::Join => {
                    bar_wrapped(ui, |ui| {
                        ui.label("Partner's address");
                        ui.add(
                            egui::TextEdit::singleline(&mut cfg.address)
                                .hint_text("192.168.1.20")
                                .desired_width(210.),
                        );
                        ui.label("Code");
                        ui.add(egui::TextEdit::singleline(&mut cfg.code).desired_width(210.));
                    });
                }
            }
            bar_wrapped(ui, |ui| {
                let changed = *cfg != saved;
                if ui
                    .add_enabled(changed, primary("Save and connect"))
                    .clicked()
                {
                    cfg.address = cfg.address.trim().into();
                    cfg.code = cfg.code.trim().into();
                    self.status = match cfg.save(&self.root) {
                        Ok(()) => "Duos Link saved".into(),
                        Err(e) => e.to_string(),
                    };
                }
                if saved.mode != Mode::Off {
                    let text =
                        self.progress.link_status.as_deref().unwrap_or(
                            "Connects while Hearthstone is open and the tracker is running",
                        );
                    styled(
                        ui,
                        text,
                        16.,
                        if text == "Connected" { AQUA } else { MUTED },
                    );
                }
            });
        });
    }
}
