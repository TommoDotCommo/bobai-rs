//! The table as you saw it, shared by the replay and the live game.
use super::*;
use egui::{Align2, FontId, Key, Rect, Sense, Stroke, pos2};
use mechabob::insights;

/// Who chose a card.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mark {
    You,
    Bob,
    Both,
}
impl Mark {
    fn of(id: i32, you: &[i32], bob: &[i32]) -> Option<Self> {
        match (id > 0 && you.contains(&id), id > 0 && bob.contains(&id)) {
            (true, true) => Some(Self::Both),
            (true, false) => Some(Self::You),
            (false, true) => Some(Self::Bob),
            _ => None,
        }
    }
    fn look(self) -> (&'static str, Color) {
        match self {
            Self::You => ("You", CREAM),
            Self::Bob => ("MechaBob", SPARK),
            Self::Both => ("Both", SPARK),
        }
    }
}
pub(super) fn tile_size(w: f32) -> egui::Vec2 {
    vec2(w, w.round() + 21.)
}
/// The look of a tile anywhere on the page.
pub(super) fn face(
    ui: &Panel,
    art: &mut Art,
    c: &Card,
    r: Rect,
    hot: bool,
    ring: Option<Color>,
    label: Option<&str>,
) {
    art.figure(
        ui,
        c,
        r,
        Look {
            hot,
            ring,
            label,
            dim: false,
        },
    );
}
impl Art {
    /// One named row of cards with the chosen ones ringed. Returns the card
    /// that was clicked.
    pub(super) fn row(
        &mut self,
        ui: &mut Panel,
        name: &str,
        note: &str,
        cards: &[Card],
        mark: impl Fn(&Card) -> Option<Mark>,
    ) -> Option<i32> {
        self.rows(ui, &[(name, note, cards)], 98., mark)
    }
    /// Cards side by side in this area, centered on the table when they fit.
    /// Returns the one that was clicked.
    pub(super) fn line<'a>(
        &mut self,
        ui: &Panel,
        r: Rect,
        middle: f32,
        w: f32,
        cards: &[Card],
        look: impl Fn(usize, &Card) -> Option<(Color, Option<&'a str>)>,
    ) -> Option<usize> {
        let gap = 6.;
        let wide = cards.len() as f32 * (w + gap) - gap;
        let left = (middle - wide / 2.).max(r.left());
        let mut picked = None;
        for (n, c) in cards.iter().enumerate() {
            let at = Rect::from_min_size(pos2(left + n as f32 * (w + gap), r.top()), tile_size(w));
            let id = ui
                .id()
                .with((at.left() as i32, at.top() as i32, &c.card_id));
            let res = ui.interact(at, id, Sense::click());
            let (ring, label) = look(n, c).unzip();
            face(ui, self, c, at, res.hovered(), ring, label.flatten());
            inspect(&res, &c.card_id);
            if res.clicked() {
                picked = Some(n);
            }
        }
        picked
    }
    /// Rows of cards on one table, each centered like in the game.
    pub(super) fn rows(
        &mut self,
        ui: &mut Panel,
        rows: &[(&str, &str, &[Card])],
        largest: f32,
        mark: impl Fn(&Card) -> Option<Mark>,
    ) -> Option<i32> {
        let rows = rows
            .iter()
            .filter(|(.., cards)| !cards.is_empty())
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return None;
        }
        let gap = 6.;
        let side = if rows.iter().all(|r| r.0.is_empty()) {
            10.
        } else {
            84.
        };
        let most = rows.iter().map(|r| r.2.len()).max().unwrap_or(0).max(7) as f32;
        let width = ui.available_width();
        let w = ((width - side - 24.) / most - gap)
            .floor()
            .clamp(48., largest.max(48.));
        let size = tile_size(w);
        let high = size.y + 12.;
        let (r, _) =
            ui.allocate_exact_size(vec2(width, high * rows.len() as f32 + 20.), Sense::hover());
        mat(ui.painter(), r);
        let mut picked = None;
        for (i, (name, note, cards)) in rows.into_iter().enumerate() {
            let top = r.top() + 13. + i as f32 * high;
            let p = ui.painter();
            if i > 0 {
                p.line_segment(
                    [
                        pos2(r.left() + 18., top - 5.),
                        pos2(r.right() - 18., top - 5.),
                    ],
                    Stroke::new(1.0_f32, Color::from_rgba_unmultiplied(214, 160, 100, 46)),
                );
            }
            if !name.is_empty() {
                let at = pos2(r.left() + 20., top + size.y * 0.42);
                p.text(at, Align2::LEFT_CENTER, name, display(17.), CREAM);
                p.text(
                    at + vec2(0., 20.),
                    Align2::LEFT_CENTER,
                    note,
                    FontId::proportional(13.5),
                    MUTED,
                );
            }
            let line = Rect::from_min_max(
                pos2(r.left() + side + 8., top),
                pos2(r.right() - 10., top + size.y),
            );
            let look = |_: usize, c: &Card| mark(c).map(Mark::look).map(|(l, c)| (c, Some(l)));
            if let Some(n) = self.line(ui, line, r.center().x, w, cards, look) {
                picked = Some(cards[n].entity_id);
            }
        }
        ui.add_space(6.);
        picked
    }
    /// The whole table. `tall` is the height it may fill with larger cards.
    pub(super) fn table(
        &mut self,
        ui: &mut Panel,
        s: &State,
        you: &[i32],
        bob: &[i32],
        tall: f32,
    ) -> Option<i32> {
        let zones = [&s.choices, &s.shop, &s.board, &s.hand];
        let used = zones.iter().filter(|z| !z.is_empty()).count().max(1) as f32;
        let largest = ((tall - 20.) / used - 33.).clamp(98., 128.).floor();
        let mark = |c: &Card| Mark::of(c.entity_id, you, bob);
        let board = format!("{} of 7", s.board.len());
        let hand = format!("{} of 10", s.hand.len());
        self.rows(
            ui,
            &[
                ("Offers", "Pick one", &s.choices),
                ("Shop", "", &s.shop),
                ("Board", board.as_str(), &s.board),
                ("Hand", hand.as_str(), &s.hand),
            ],
            largest,
            mark,
        )
    }
}
fn result_color(result: &str) -> Color {
    match result {
        "Win" => AQUA,
        "Loss" => ROSE,
        _ => MUTED,
    }
}
/// Every decision on one line. Ticks show where you and MechaBob disagreed.
fn scrubber(
    ui: &mut Panel,
    tape: &Tape,
    step: &mut usize,
    disagreements: &[usize],
    mistakes: &[usize],
) {
    let max = tape.steps.len() - 1;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(*step > 0, egui::Button::new("‹"))
            .on_hover_text("Previous decision · Left arrow")
            .clicked()
        {
            *step -= 1;
        }
        let (r, res) = ui.allocate_exact_size(
            vec2(ui.available_width() - 44., 32.),
            Sense::click_and_drag(),
        );
        let line = Rect::from_min_max(
            pos2(r.left() + 8., r.center().y - 2.5),
            pos2(r.right() - 8., r.center().y + 2.5),
        );
        let x = |i: usize| line.left() + line.width() * i as f32 / max.max(1) as f32;
        if (res.dragged() || res.clicked())
            && let Some(at) = res.interact_pointer_pos()
        {
            let part = ((at.x - line.left()) / line.width()).clamp(0., 1.);
            *step = (part * max as f32).round() as usize;
        }
        let p = ui.painter();
        p.rect_filled(line, 2.5, LIFT);
        // Quiet gaps between turns.
        for (i, pair) in tape.steps.windows(2).enumerate() {
            if pair[0].state.turn != pair[1].state.turn {
                let at = (x(i) + x(i + 1)) / 2.;
                p.line_segment(
                    [pos2(at, line.top()), pos2(at, line.bottom())],
                    Stroke::new(2.0_f32, INK),
                );
            }
        }
        for (list, color, up) in [(disagreements, MUTED, true), (mistakes, ROSE, false)] {
            for &i in list {
                let (a, b) = if up {
                    (line.top() - 7., line.top() - 2.)
                } else {
                    (line.bottom() + 2., line.bottom() + 8.)
                };
                p.line_segment([pos2(x(i), a), pos2(x(i), b)], Stroke::new(2.0_f32, color));
            }
        }
        p.circle_filled(pos2(x(*step), line.center().y), 8., CREAM);
        if let Some(at) = res.hover_pos() {
            let part = ((at.x - line.left()) / line.width()).clamp(0., 1.);
            let i = (part * max as f32).round() as usize;
            let s = &tape.steps[i];
            res.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("Turn {} · {}", s.state.turn, s.spoken()));
        }
        if ui
            .add_enabled(*step < max, egui::Button::new("›"))
            .on_hover_text("Next decision · Right arrow")
            .clicked()
        {
            *step += 1;
        }
    });
    bar_wrapped(ui, |ui| {
        ui.label(
            Text::new(format!("Decision {} of {}", *step + 1, max + 1))
                .size(15.)
                .color(MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (label, list, tip) in [
                (
                    "Next mistake",
                    mistakes,
                    "Turns you lost after refreshing or upgrading past a buy MechaBob wanted.\nRed ticks below the line · M",
                ),
                (
                    "Next disagreement",
                    disagreements,
                    "You did something else, not the same moves in another order.\nTicks above the line · D",
                ),
            ] {
                let button = egui::Button::new(format!("{label} · {}", list.len()));
                if ui
                    .add_enabled(!list.is_empty(), button)
                    .on_hover_text(tip)
                    .clicked()
                    && let Some(i) = insights::next_after(list, *step)
                {
                    *step = i;
                }
            }
        });
    });
}
/// What you did beside what MechaBob wanted.
/// Returns whether the player wants to remember this decision, or to flag it.
fn verdict(
    ui: &mut Panel,
    step: &mechabob::coach::Step,
    result: Option<&String>,
    flagged: bool,
) -> [bool; 2] {
    let s = &step.state;
    ui.add_space(4.);
    let asked = bar(ui, |ui| {
        resources(ui, s);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let remember = ui
                .button("Remember this")
                .on_hover_text("Write a note that comes back in the game at this moment")
                .clicked();
            let flag = !step.suggested.is_empty() && {
                let (name, tip) = if flagged {
                    ("Flagged", "Open this flag")
                } else {
                    (
                        "Flag advice",
                        "MechaBob is wrong here. Say later what was better",
                    )
                };
                ui.button(name).on_hover_text(tip).clicked()
            };
            // The chart above says it too, in case there is no room.
            if let Some(result) = result.filter(|_| ui.available_width() > 130.) {
                ui.add_space(6.);
                ui.label(
                    Text::new(match result.as_str() {
                        "Win" => "Won the fight",
                        "Loss" => "Lost the fight",
                        "Tie" => "Tied the fight",
                        other => other,
                    })
                    .size(15.)
                    .color(result_color(result)),
                );
            }
            [remember, flag]
        })
        .inner
    });
    ui.add_space(4.);
    let agreed = step.agrees() == Some(true) && !step.suggested.is_empty();
    if agreed {
        ui.horizontal(|ui| {
            head(ui, Mood::Glad, 21.);
            ui.vertical(|ui| {
                tag(ui, "You and MechaBob");
                styled(ui, step.spoken(), 22., SPARK);
            });
        });
    } else {
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                tag(ui, "You");
                styled(ui, step.spoken(), 22., CREAM);
            });
            cols[1].horizontal(|ui| {
                head(ui, Mood::Ready, 21.);
                ui.vertical(|ui| {
                    tag(ui, "MechaBob");
                    if step.suggested.is_empty() {
                        ui.label("No advice was recorded");
                    } else {
                        styled(ui, &step.suggested, 22., SPARK);
                    }
                });
            });
        });
    }
    if !step.detail.is_empty() {
        styled(ui, &step.detail, 15.5, MUTED);
    }
    ui.add_space(6.);
    asked
}
/// A page with nothing to show yet, and the way forward.
pub(super) fn empty(ui: &mut Panel, title: &str, text: &str, button: &str) -> bool {
    let mut clicked = false;
    ui.add_space(36.);
    ui.scope(|ui| {
        ui.vertical_centered(|ui| {
            // He waits behind his bar until there is something to look at.
            let (r, _) = ui.allocate_exact_size(vec2(300., 196.), Sense::hover());
            let foot = egui::pos2(r.center().x, r.bottom() - 22.);
            glow(
                ui.painter(),
                foot - vec2(0., 84.),
                vec2(210., 130.),
                Color::from_rgba_unmultiplied(232, 150, 76, 70),
            );
            bob(ui.painter(), Mood::Ready, foot, 172.);
            counter(
                ui.painter(),
                Rect::from_min_size(egui::pos2(r.left(), foot.y), vec2(r.width(), 20.)),
            );
            ui.add_space(14.);
            ui.label(Text::new(title).font(display(30.)).color(CREAM));
            ui.set_max_width(ui.available_width().min(560.));
            ui.label(Text::new(text).color(MUTED));
            ui.add_space(8.);
            if !button.is_empty() {
                clicked = ui.add(primary(button)).clicked();
            }
        });
        ui.add_space(10.);
    });
    clicked
}
impl Desk {
    pub(super) fn replay_keys(&mut self, ctx: &egui::Context) {
        let Some((_, tape)) = self.records.get(self.game) else {
            return;
        };
        if tape.steps.is_empty() {
            return;
        }
        let max = tape.steps.len() - 1;
        let hit = |key| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(key));
        let paging = paging(ctx);
        let next = |list: Vec<usize>| insights::next_after(&list, self.step).unwrap_or(self.step);
        self.step = if hit(Key::ArrowRight) && !paging {
            (self.step + 1).min(max)
        } else if hit(Key::ArrowLeft) && !paging {
            self.step.saturating_sub(1)
        } else if hit(Key::ArrowDown) {
            tape.turn_from(self.step, true)
        } else if hit(Key::ArrowUp) {
            tape.turn_from(self.step, false)
        } else if hit(Key::D) {
            next(tape.disagreements())
        } else if hit(Key::M) {
            next(tape.mistakes())
        } else {
            return;
        };
    }
    pub(super) fn replay(&mut self, ui: &mut Panel) {
        if self.records.is_empty() {
            if empty(
                ui,
                "No matches yet",
                "Play a game with MechaBob running, or import the Hearthstone logs already on this computer.",
                "Import logs",
            ) {
                self.job("import");
            }
            return;
        }
        self.game = self.game.min(self.records.len() - 1);
        self.sync_flags();
        self.preview_step();
        let (name, tape) = &self.records[self.game];
        if tape.steps.is_empty() {
            ui.label("No decisions were recorded in this match.");
            return;
        }
        self.step = self.step.min(tape.steps.len() - 1);
        self.progress
            .turns(ui, self.game, tape, &self.cat, &mut self.step);
        scrubber(
            ui,
            tape,
            &mut self.step,
            &tape.disagreements(),
            &tape.mistakes(),
        );
        let step = &tape.steps[self.step];
        let s = &step.state;
        let flagged = self.flags.has(s);
        let [remember, flag] = verdict(ui, step, tape.fights.get(&s.turn), flagged);
        self.art.table(
            ui,
            s,
            &[step.played, step.target],
            &[step.recommended, step.aim],
            0.,
        );
        ui.add_space(4.);
        if let Some(i) = tabs(
            ui,
            &["Decision", "Combat", "Gold", "Match review"],
            self.tab,
        ) {
            self.tab = i;
        }
        let name = name.clone();
        if remember {
            self.note_from(self.game, self.step);
        }
        if flag {
            self.flag_step(self.game, self.step);
        }
        match self.tab {
            0 => self.decision_tab(ui, &name),
            1 => self.combat_tab(ui, &name),
            2 => self.gold_tab(ui),
            _ => self.review_tab(ui),
        }
    }
    /// Offline previews can ask for a certain kind of decision.
    fn preview_step(&mut self) {
        if self.shot.is_none() {
            return;
        }
        let steps = &self.records[self.game].1.steps;
        let tape = &self.records[self.game].1;
        let found = if env::var_os("BOBAI_TEST_LAB").is_some() {
            steps.iter().position(|step| {
                tape.teams.get(&step.state.turn).is_some_and(|b| {
                    b[0].board.len() >= 3
                        && !mechabob::combat::position_sensitive(&b[0].board, &self.cat)
                        && b.iter()
                            .all(|v| mechabob::combat::wave_blockers(v).next().is_none())
                })
            })
        } else if env::var_os("BOBAI_TEST_BOARD").is_some() {
            steps.iter().position(|step| {
                step.state.board.len() == 7 && step.state.shop.len() >= 5 && step.state.gold >= 3
            })
        } else {
            env::var("BOBAI_TEST_DECISION")
                .ok()
                .and_then(|n| n.parse::<usize>().ok())
                .map(|n| n.saturating_sub(1))
        };
        if let Some(i) = found {
            self.step = i;
        }
        if let Some(n) = env::var("BOBAI_TEST_TAB").ok().and_then(|n| n.parse().ok()) {
            self.tab = n;
        }
    }
    /// The second opinion on a recorded decision. Opening it asks for it.
    fn ahead(&mut self, ui: &mut Panel, name: &str) {
        let (game, n) = (self.game, self.step);
        if !mechabob::second::fits(&self.records[game].1.steps[n].state) {
            return;
        }
        let id = ui.id().with(("ahead", name, self.step));
        section(ui, "Look ahead", |ui| {
            ui.small("Plays each move forward in the practice engine with random shops. It wins more in simulated games, but players make its moves less often than MechaBob's.");
            let step = &self.records[game].1.steps[n];
            let plan = ui
                .data_mut(|d| d.get_temp::<Vec<mechabob::planner::Action>>(id))
                .unwrap_or_else(|| {
                    let plan = step.reconsider(&self.cat);
                    ui.data_mut(|d| d.insert_temp(id, plan.clone()));
                    plan
                });
            let (state, ally) = (step.state.clone(), step.ally.clone());
            if let Some(second) = self.second(ui.ctx(), &state, &ally, &plan) {
                second_ui(ui, &second);
            }
        });
    }
    fn decision_tab(&mut self, ui: &mut Panel, name: &str) {
        let tape = &self.records[self.game].1;
        let step = &tape.steps[self.step];
        let s = &step.state;
        if step.action == "ROLL" {
            let budget = mechabob::economy::Budget::new(s);
            let hint = budget.hint();
            if !step.detail.contains(&hint) {
                styled(
                    ui,
                    format!("Before this refresh · {hint}"),
                    16.,
                    if budget.crosses_reserve { HONEY } else { CREAM },
                );
            }
        }
        if !step.comparison.choices.is_empty() {
            comparison(ui, &step.comparison);
        } else if s.phase == "recruit" {
            section(ui, "Ask today's planner", |ui| {
                ui.small("Uses the saved state and partner board. Opponent scouting and personal adjustments from that game are unavailable.");
                let id = ui.id().with((name, self.step));
                let line = ui
                    .data_mut(|d| d.get_temp::<Vec<mechabob::planner::Action>>(id))
                    .unwrap_or_else(|| {
                        let plan = step.reconsider(&self.cat);
                        ui.data_mut(|d| d.insert_temp(id, plan.clone()));
                        plan
                    });
                if let Some(a) = line.first() {
                    styled(ui, &a.text, 18., SPARK);
                    rich(ui, &a.detail);
                    comparison(ui, &a.comparison);
                }
            });
        }
        self.ahead(ui, name);
        let tape = &self.records[self.game].1;
        let step = &tape.steps[self.step];
        let s = &step.state;
        if !s.choices.is_empty() {
            section(ui, "How MechaBob ranks these offers", |ui| {
                for (i, offer) in mechabob::planner::ranked_offers(s, &self.cat)
                    .iter()
                    .enumerate()
                {
                    let picked = if offer.card.entity_id == step.played {
                        " · your pick"
                    } else {
                        ""
                    };
                    rich(
                        ui,
                        format!("{}. {}{picked}  {}", i + 1, offer.card.name, offer.reason),
                    );
                }
            });
        }
        if s.phase == "recruit" && !s.alternate && s.choices.is_empty() {
            let seen = step.ally_turn.map(|turn| mechabob::log::Seen {
                turn,
                board: step.ally.clone(),
                ..Default::default()
            });
            let partner = mechabob::planner::Partner::new(s, &self.cat, seen.as_ref(), None);
            let own = mechabob::planner::fit(&s.board, &self.cat).map(|x| x.0);
            outlook_ui(
                ui,
                s.shop.iter().filter(|c| c.minion()).map(|c| {
                    (
                        c.name.clone(),
                        mechabob::view::outlook(c, &self.cat, own, partner.build),
                    )
                }),
            );
        }
        if !step.ally.is_empty() {
            section(ui, "Partner's board, last seen", |ui| {
                self.art.row(ui, "Partner", "", &step.ally, |_| None);
            });
        }
        companions_ui(ui, &self.cat, s);
        if let Some(pace) = mechabob::coach::pace(s, &self.records[self.game + 1..]) {
            rich(ui, pace).on_hover_text("Compared with the last logged recruit decision in each prior game. Raw stats exclude effects and partner boards.");
        }
        if !step.time.is_empty() {
            ui.small(format!("{} · Recorded by v{}", step.time, tape.engine));
        }
    }
    fn combat_tab(&mut self, ui: &mut Panel, name: &str) {
        let tape = &self.records[self.game].1;
        let s = &tape.steps[self.step].state;
        if !tape.stages.contains_key(&s.turn)
            && !tape.waves.iter().any(|w| w.left.turn == s.turn)
            && !tape.teams.contains_key(&s.turn)
        {
            ui.label("No combat was recorded for this turn.");
            return;
        }
        stages::show(ui, &mut self.art, &self.cat, tape, self.game, s.turn);
        self.sandbox.show(
            ui,
            &self.cat,
            tape,
            name,
            s.turn,
            self.shot.is_some() && env::var_os("BOBAI_TEST_TRACE").is_some(),
        );
        if let Some(team) = tape.teams.get(&s.turn) {
            let preview = self.shot.is_some() && env::var_os("BOBAI_TEST_LAB").is_some();
            egui::CollapsingHeader::new("Test Duos positioning")
                .default_open(preview)
                .open(std::mem::take(&mut self.show_move).then_some(true))
                .show(ui, |ui| {
                    self.lab
                        .show(ui, team, &self.cat, &mut self.art, (self.game, s.turn));
                });
            section(ui, "All four combat boards", |ui| {
                for (role, seen) in ["Your team", "", "Enemy team", ""].into_iter().zip(team) {
                    if !role.is_empty() {
                        tag(ui, role);
                    }
                    rich(ui, &seen.hero);
                    self.art.row(ui, "", "", &seen.board, |_| None);
                }
            });
        } else {
            section(ui, "Observed combat waves", |ui| {
                for wave in tape.waves.iter().filter(|w| w.left.turn == s.turn) {
                    for seen in [&wave.left, &wave.right] {
                        rich(ui, &seen.hero);
                        self.art.row(ui, "", "", &seen.board, |_| None);
                    }
                }
            });
        }
        let hits = tape
            .attacks
            .iter()
            .filter(|hit| hit.turn == s.turn)
            .collect::<Vec<_>>();
        if !hits.is_empty() {
            ui.collapsing(format!("Recorded attacks · Turn {} · {} exchanges",s.turn,hits.len()),|ui|{
                ui.small("Stats at target confirmation. HP is shown in attacker / defender order when the attack flag clears. Missing events are skipped.");
                let mut wave=0;
                for (i,hit) in hits.iter().enumerate(){
                    if wave!=hit.wave {
                        wave=hit.wave;
                        tag(ui,format!("Wave {wave} · {}",if hit.ours{"Your board"}else{"Partner board"}));
                    }
                    let hp=hit.after.map(|(a,b)|format!("   ·   HP {a} / {b}")).unwrap_or_default();
                    styled(ui,format!("{}   {} → {}{hp}",i+1,hit.attacker,hit.defender),16.,if hit.friendly{AQUA}else{ROSE});
                }
            });
        }
        let mut effects = std::collections::BTreeSet::new();
        let mut powers = std::collections::BTreeSet::new();
        let mut secrets = std::collections::BTreeSet::new();
        for b in tape
            .waves
            .iter()
            .filter(|w| w.left.turn == s.turn)
            .flat_map(|w| [&w.left, &w.right])
        {
            if let Some(d) = b.deity
                && let Some(name) = d.name()
                && b.board.iter().any(|c| c.is("ABERRATION"))
                && secrets.insert((&b.hero, name))
            {
                styled(
                    ui,
                    format!(
                        "{} · {} {}/{} · {} deaths left",
                        b.hero, name, d.attack, d.health, d.remaining
                    ),
                    16.,
                    CREAM,
                );
            }
            for key in &b.secrets {
                if secrets.insert((&b.hero, key)) {
                    styled(
                        ui,
                        format!(
                            "{} · Secret · {}",
                            b.hero,
                            mechabob::combat::secret_name(key)
                        ),
                        16.,
                        CREAM,
                    );
                }
            }
            for c in &b.board {
                if c.divine_shield && c.combat.extra_shields > 0 {
                    rich(
                        ui,
                        format!(
                            "{} · {} · Divine Shield absorbs {} hits",
                            b.hero,
                            c.name,
                            1 + u16::from(c.combat.extra_shields)
                        ),
                    );
                }
                if let Some(n) = c.rituals
                    && effects.insert(c.entity_id)
                {
                    rich(
                        ui,
                        format!("{} · {} · {n} Unholy Ritual stacks", b.hero, c.name),
                    );
                    rich(
                        ui,
                        "Each trigger attempts one Skeleton per stack. Excess summons can buff Catacomb Crasher boards.",
                    );
                }
                if c.name == "Timewarped Rylak" && effects.insert(c.entity_id) {
                    rich(
                        ui,
                        format!("{} · Rylak triggers adjacent Battlecries", b.hero),
                    );
                }
            }
            if let Some(text) = b.power.map(FightPower::explain)
                && powers.insert(&b.hero)
            {
                rich(ui, format!("{} · {text}", b.hero));
            }
            if let Some(n) = b.whelp
                && powers.insert(&b.hero)
            {
                rich(
                    ui,
                    format!(
                        "{} · Broodmother · Next Whelp {n}/{n} at first sighting",
                        b.hero
                    ),
                );
                rich(
                    ui,
                    "Every fourth friendly death summons a Whelp that attacks immediately. The next Whelp gains +1/+1.",
                );
            }
        }
        let blockers = tape
            .waves
            .iter()
            .filter(|w| w.left.turn == s.turn)
            .flat_map(|w| [&w.left, &w.right])
            .flat_map(mechabob::combat::wave_blockers)
            .collect::<std::collections::BTreeSet<_>>();
        if !blockers.is_empty() {
            styled(
                ui,
                format!(
                    "Missing combat details · {}",
                    blockers
                        .into_iter()
                        .map(mechabob::combat::blocker_detail)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                16.,
                HONEY,
            );
        }
    }
    fn gold_tab(&mut self, ui: &mut Panel) {
        let tape = &self.records[self.game].1;
        let turns = tape.economy();
        let turn = tape.steps[self.step].state.turn;
        if turns.iter().all(|t| t.buys + t.passes + t.rolls == 0) {
            ui.label("No purchases or refreshes were recorded.");
            return;
        }
        ui.small(
            "Select a row to open that turn. Spending is estimated from logged choices and prices.",
        );
        let widths = [70., 80., 80., 150., 110.];
        let line = |ui: &mut Panel, cells: [String; 5], color, r: Rect| {
            let mut x = r.left() + 10.;
            for (text, w) in cells.into_iter().zip(widths) {
                ui.painter().text(
                    pos2(x, r.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(15.),
                    color,
                );
                x += w;
            }
        };
        let width = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(width, 24.), Sense::hover());
        line(
            ui,
            ["Turn", "Buys", "Passes", "Refreshes", "Refresh gold"].map(String::from),
            MUTED,
            r,
        );
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            for t in &turns {
                let (r, res) = ui.allocate_exact_size(vec2(width, 28.), Sense::click());
                if t.turn == turn || res.hovered() {
                    ui.painter().rect_filled(
                        r,
                        6.,
                        if t.turn == turn { LIFT } else { SURFACE },
                    );
                }
                let rolls = if t.free > 0 {
                    format!("{} ({} free)", t.rolls, t.free)
                } else {
                    t.rolls.to_string()
                };
                line(
                    ui,
                    [
                        t.turn.to_string(),
                        t.buys.to_string(),
                        t.passes.to_string(),
                        rolls,
                        if t.gold > 0 { format!("~{}g", t.gold) } else { "–".into() },
                    ],
                    CREAM,
                    r,
                );
                if let Some(i) = t.reserve_break {
                    let spot = Rect::from_min_max(pos2(r.right() - 150., r.top() + 1.), r.max);
                    if ui
                        .put(spot, egui::Button::new(Text::new("Below buy price").size(13.5)).small())
                        .on_hover_text("Open the first refresh that left less than a standard minion costs, before sales or discounts.")
                        .clicked()
                    {
                        self.step = i;
                    }
                }
                if res
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.step = t.first_roll.unwrap_or(t.first);
                }
            }
        });
        let missed = turns
            .iter()
            .flat_map(|t| t.triples.iter().map(move |(i, name)| (t.turn, *i, name)))
            .collect::<Vec<_>>();
        if !missed.is_empty() {
            ui.add_space(8.);
            tag(ui, "Refreshed past a triple");
            for (turn, i, name) in missed {
                if link_button(ui, format!("Turn {turn} · {name}")).clicked() {
                    self.step = i;
                }
            }
            ui.small("You owned two copies. The refresh may still have been right.");
        }
    }
    fn review_tab(&mut self, ui: &mut Panel) {
        let tape = &self.records[self.game].1;
        if let Some(luck) = self.progress.luck(self.game) {
            rich(ui, luck).on_hover_text(
                "Uses the recorded opening boards. Simulation errors and missing effects also move this number.",
            );
        }
        let highlights = tape.highlights();
        if !highlights.is_empty() {
            tag(ui, "Buys passed up before a loss");
            for h in highlights {
                if link_button(ui, &h.title).clicked() {
                    self.step = h.index;
                }
                rich(ui, &h.detail);
            }
            ui.add_space(6.);
        }
        let moves = self
            .positions
            .entry(self.game)
            .or_insert_with(|| tape.position_reviews(&self.cat));
        if !moves.is_empty() {
            tag(ui, "Positioning that simulated better");
            for r in moves {
                if link_button(ui, &r.label).clicked() {
                    self.step = r.step;
                    self.lab.load_move(self.game, r);
                    self.show_move = true;
                    self.tab = 1;
                }
            }
            ui.add_space(6.);
        }
        if let Some(i) = score_ui(ui, &tape.scorecard(&self.records[self.game + 1..])) {
            self.step = i;
        }
        // The card above already shows the grade.
        for line in tape.report() {
            if line.starts_with("Combat grade") {
                continue;
            }
            rich(ui, line);
        }
    }
    pub(super) fn live(&mut self, ui: &mut Panel) {
        let mut second = None;
        if self.settings.second && !self.snapshot.0.plan.is_empty() {
            let v = &self.snapshot.0;
            if let Some(s) = v.build_state.clone() {
                let (ally, plan) = (v.ally.clone(), v.plan.clone());
                second = self.second(ui.ctx(), &s, &ally, &plan);
            }
        }
        let (v, state) = &self.snapshot;
        let Some(s) = state else {
            let last = self.records.first().and_then(|(name, tape)| {
                let (i, step) = tape
                    .steps
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, s)| !s.state.board.is_empty())?;
                Some((name, i, step))
            });
            let page = scene(
                ui,
                self.scroll,
                Mood::Asleep,
                "Waiting for a game",
                "Your next move, odds and board appear here when a Solo or Duos match starts.",
                &["Practice table", "Ten quick drills"],
            );
            if let Some((name, i, step)) = last {
                let mut open = false;
                bar(ui, |ui| {
                    heading(ui, "Last recorded board");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        open = ui.button("Open in replay").clicked();
                    });
                });
                styled(ui, match_title(name), 15., MUTED);
                let note = format!("Turn {}", step.state.turn);
                self.art
                    .row(ui, "Board", &note, &step.state.board, |_| None);
                if open {
                    self.open_step(0, i);
                }
            }
            if let Some(i) = page {
                self.page = [TABLE, DRILLS][i];
            }
            return;
        };
        box_ui(ui, |ui| {
            resources(ui, s);
            for fight in &v.prior_fights {
                ui.add_space(6.);
                styled(ui, fight.title, 17., CREAM);
                styled(ui, &fight.matchup, 15., MUTED);
                odds_bar(ui, fight.odds);
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                let mood = if v.in_combat {
                    Mood::odds(v.odds)
                } else {
                    Mood::Ready
                };
                head(ui, mood, 33.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    tag(ui, if v.in_combat { "Combat" } else { "Your move" });
                    styled(ui, &v.advice.name, 26., SPARK);
                    styled(ui, &v.advice.detail, 15.5, MUTED);
                });
            });
            for (i, a) in v.plan.iter().enumerate().take(3).skip(1) {
                rich(ui, format!("{}   {}", i + 1, a.text));
            }
            if let Some(second) = &second {
                second_ui(ui, second);
            }
            if let Some((_, hint)) = v.focus_hint() {
                rich(ui, hint);
            }
            if let Some(a) = v.plan.first() {
                comparison(ui, &a.comparison);
            }
            if v.stale_odds && v.odds.is_some() {
                ui.label(
                    Text::new("Odds hidden. You last saw this opponent over two turns ago.")
                        .color(MUTED),
                );
            } else if let Some(odds) = v.odds {
                ui.add_space(6.);
                styled(ui, &v.matchup, 15., MUTED);
                odds_bar(ui, odds);
            }
        });
        let advised = v
            .plan
            .first()
            .map_or([0; 2], |a| [a.target_entity_id, a.effect_target_entity_id]);
        self.art.table(ui, s, &[], &advised, 0.);
        section(ui, "Board strength and all notes", |ui| {
            if !v.strength.is_empty() {
                rich(ui, &v.strength);
                if let Some(pct) = v.share {
                    ui.add(
                        egui::ProgressBar::new(pct as f32 / 100.)
                            .fill(AQUA)
                            .text("Attack + health · You vs scouted opponent"),
                    );
                }
            }
            for (label, detail) in &v.notes {
                rich(ui, format!("{label} · {detail}"));
            }
            if let Some(pace) = mechabob::coach::pace(s, &self.records) {
                rich(ui, pace).on_hover_text("Compared with the last logged recruit decision in each prior game. Raw stats exclude effects and partner boards.");
            }
            if let Some(p) = self.profile.models[usize::from(s.mode != "duos")].estimate(s) {
                rich(
                    ui,
                    format!("Historical board model · {:.0}% win estimate", 100. * p),
                );
            }
        });
        companions_ui(ui, &self.cat, s);
        outlook_ui(
            ui,
            s.shop.iter().filter_map(|c| {
                let b = v
                    .badges
                    .iter()
                    .find(|b| b.zone == 0 && b.slot == c.zone_position)?;
                Some((c.name.clone(), b.outlook.clone()?))
            }),
        );
        if !v.passes.is_empty() {
            box_ui(ui, |ui| {
                tag(ui, "Keep or pass · Team win chance");
                if v.passes.iter().all(|p| p.close()) {
                    ui.label("No clear combat edge. Passing costs 1g extra.");
                }
                for r in &v.passes {
                    if let Some(c) = s.shop.get(r.shop) {
                        rich(
                            ui,
                            format!("#{} {}  ·  {}", r.shop + 1, c.name, r.summary()),
                        );
                        rich(ui, r.detail(c.cost));
                    }
                }
                ui.small("400 trials each. Assumes portal and immediate play on recently seen boards. Excludes Battlecries, sale triggers and future scaling. Small gaps can be noise.");
            });
        }
    }
}
