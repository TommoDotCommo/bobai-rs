//! Free-form fights between any two boards, with codes for sharing them.
use super::*;
use bobai::{board_code, log::Wave};
use egui::{Align2, FontId, Rect, Sense, Stroke};

#[derive(Default)]
pub(super) struct Simulator {
    wave: Wave,
    enemy: bool,
    slot: usize,
    search: String,
    golden: bool,
    code: String,
    note: String,
    result: Option<Result<[i32; 3], String>>,
    job: Option<mpsc::Receiver<Result<[i32; 3], String>>>,
}
impl Simulator {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }
    fn load(&mut self, wave: Wave, note: impl Into<String>) {
        self.wave = wave;
        self.note = note.into();
        self.slot = 0;
        self.changed();
    }
    /// Any edit makes the old odds and a running trial out of date.
    fn changed(&mut self) {
        self.result = None;
        self.job = None;
    }
    fn board(&mut self) -> &mut Vec<Card> {
        if self.enemy {
            &mut self.wave.right.board
        } else {
            &mut self.wave.left.board
        }
    }
    fn run(&mut self, cat: &Arc<Catalog>) {
        let (tx, rx) = mpsc::channel();
        let (wave, cat) = (self.wave.clone(), cat.clone());
        thread::spawn(move || {
            let _ = tx.send(board_code::simulate(&wave, &cat).map_err(|e| e.to_string()));
        });
        self.result = None;
        self.job = Some(rx);
    }
    fn side(&mut self, ui: &mut Panel, art: &mut Art, enemy: bool) {
        let seen = if enemy {
            &self.wave.right
        } else {
            &self.wave.left
        };
        let mut pick = None;
        box_ui(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                tag(ui, if enemy { "ENEMY" } else { "YOU" });
                if !seen.hero.is_empty() && !matches!(seen.hero.as_str(), "You" | "Enemy") {
                    rich(ui, &seen.hero);
                }
                ui.small(format!("{}/7 minions", seen.board.len()));
                if ui
                    .selectable_label(self.enemy == enemy, "Add minions here")
                    .clicked()
                {
                    pick = Some(seen.board.len().saturating_sub(1));
                }
            });
            if seen.board.is_empty() {
                ui.label("Empty board");
                return;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let w = ((ui.available_width() + 6.) / 7. - 6.)
                    .clamp(66., 104.)
                    .floor();
                for (i, c) in seen.board.iter().enumerate() {
                    let (r, res) = ui.allocate_exact_size(vec2(w, w + 42.), Sense::click());
                    let active = self.enemy == enemy && self.slot == i;
                    let p = ui.painter();
                    p.rect_filled(r, 9., INK);
                    let picture = Rect::from_min_size(r.min + vec2(5., 5.), vec2(w - 10., w - 10.));
                    art.portrait(ui, &c.card_id, picture);
                    let p = ui.painter();
                    p.rect_stroke(
                        r,
                        9.,
                        Stroke::new(
                            if active { 2.0_f32 } else { 1.0_f32 },
                            if active {
                                AQUA
                            } else if c.golden {
                                HONEY
                            } else {
                                EDGE_LINE
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        r.center_bottom() - vec2(0., 34.),
                        Align2::CENTER_CENTER,
                        fit(ui, &c.name, FontId::proportional(12.), w - 8.),
                        FontId::proportional(12.),
                        CREAM,
                    );
                    p.text(
                        r.center_bottom() - vec2(0., 15.),
                        Align2::CENTER_CENTER,
                        format!("{} / {}", c.attack, c.health),
                        FontId::proportional(15.),
                        HONEY,
                    );
                    inspect(&res, &c.card_id);
                    if res
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        pick = Some(i);
                    }
                }
            });
        });
        if let Some(i) = pick {
            self.enemy = enemy;
            self.slot = i;
        }
    }
    fn edit(&mut self, ui: &mut Panel) {
        let slot = self.slot;
        let n = self.board().len();
        if slot >= n {
            return;
        }
        let mut changed = false;
        let mut action = "";
        box_ui(ui, |ui| {
            let c = &mut self.board()[slot];
            styled(ui, format!("{} · slot {}", c.name, slot + 1), 17., HONEY);
            ui.horizontal_wrapped(|ui| {
                for (v, low, label) in [(&mut c.attack, 0, "ATK  "), (&mut c.health, 1, "HP  ")] {
                    changed |= ui
                        .add(egui::DragValue::new(v).range(low..=1_000_000).prefix(label))
                        .changed();
                }
                for (v, label) in [
                    (&mut c.taunt, "Taunt"),
                    (&mut c.divine_shield, "Shield"),
                    (&mut c.reborn, "Reborn"),
                    (&mut c.windfury, "Windfury"),
                    (&mut c.venomous, "Venomous"),
                ] {
                    changed |= ui.checkbox(v, label).changed();
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (label, on) in [
                    ("Move left", slot > 0),
                    ("Move right", slot + 1 < n),
                    ("Duplicate", n < 7),
                    ("Remove", true),
                ] {
                    if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                        action = label;
                    }
                }
            });
        });
        let board = self.board();
        match action {
            "Move left" => {
                board.swap(slot, slot - 1);
                self.slot -= 1;
            }
            "Move right" => {
                board.swap(slot, slot + 1);
                self.slot += 1;
            }
            "Duplicate" => {
                let c = board[slot].clone();
                board.insert(slot + 1, c);
                self.slot += 1;
            }
            "Remove" => {
                board.remove(slot);
                self.slot = slot.min(n.saturating_sub(2));
            }
            _ => {}
        }
        if changed || !action.is_empty() {
            board_code::renumber(self.board());
            self.changed();
        }
    }
    fn add(&mut self, ui: &mut Panel, cat: &Catalog) {
        box_ui(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                tag(
                    ui,
                    if self.enemy {
                        "ADD TO ENEMY"
                    } else {
                        "ADD TO YOU"
                    },
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Minion name")
                        .desired_width(230.),
                );
                ui.checkbox(&mut self.golden, "Golden");
            });
            let query = self.search.trim().to_lowercase();
            if query.len() < 2 {
                return;
            }
            let mut found = cat
                .cards
                .values()
                .filter(|d| {
                    d.card_type == "MINION"
                        && d.is_pool_minion
                        && d.normal_db.is_none()
                        && d.name.to_lowercase().contains(&query)
                })
                .collect::<Vec<_>>();
            found.sort_by(|a, b| (a.tier, &a.name).cmp(&(b.tier, &b.name)));
            if found.is_empty() {
                ui.small("No minion in the current pool matches.");
            }
            let full = self.board().len() >= 7;
            ui.horizontal_wrapped(|ui| {
                for d in found.into_iter().take(14) {
                    let r = ui.add_enabled(
                        !full,
                        egui::Button::new(format!("{} · T{}", d.name, d.tier)),
                    );
                    inspect(&r, &d.card_id);
                    if r.clicked() {
                        // Golden cards have their own entry with golden text.
                        let gold = board_code::golden(d, cat).filter(|_| self.golden);
                        let d = gold.unwrap_or(d);
                        let c = board_code::fresh(d, self.golden);
                        let board = self.board();
                        board.push(c);
                        board_code::renumber(board);
                        self.slot = self.board().len() - 1;
                        self.changed();
                    }
                }
            });
            if full {
                ui.small("This board is full.");
            }
        });
    }
}
impl Desk {
    /// The recorded fight nearest to the open replay decision.
    fn replay_fight(&self) -> Option<(Wave, String)> {
        let (name, tape) = self.records.get(self.game)?;
        let turn = tape.steps.get(self.step).map_or(0, |s| s.state.turn);
        let wave = tape
            .waves
            .iter()
            .filter(|w| !w.left.board.is_empty() && !w.right.board.is_empty())
            .min_by_key(|w| (w.left.turn < turn, (w.left.turn - turn).abs()))?;
        Some((wave.clone(), format!("Turn {} · {name}", wave.left.turn)))
    }
    pub(super) fn simulator_page(&mut self, ui: &mut Panel) {
        let sim = &self.simulator;
        if let Some(rx) = &sim.job
            && let Ok(result) = rx.try_recv()
        {
            self.simulator.result = Some(result);
            self.simulator.job = None;
        }
        ui.label("Build two boards and see who wins. Start from a recorded fight, your live board or a friend's code.");
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Load replay fight")
                .on_hover_text("Uses the game and turn open on the Replay page.")
                .clicked()
            {
                match self.replay_fight() {
                    Some((w, note)) => self.simulator.load(w, note),
                    None => self.simulator.note = "No recorded fight to load".into(),
                }
            }
            if ui.button("Load my live board").clicked() {
                match self.snapshot.1.as_ref().filter(|s| !s.board.is_empty()) {
                    Some(s) => {
                        let sim = &mut self.simulator;
                        let mut wave = std::mem::take(&mut sim.wave);
                        wave.left = bobai::log::Seen {
                            hero: s.hero.clone().unwrap_or_default(),
                            tier: s.tavern_tier,
                            turn: s.turn,
                            gems: s.gems,
                            deity: s.deity,
                            board: s.board.clone(),
                            ..Default::default()
                        };
                        sim.load(wave, format!("Your board on turn {}", s.turn));
                    }
                    None => self.simulator.note = "No live board right now".into(),
                }
            }
            if ui.button("Swap sides").clicked() {
                let w = &mut self.simulator.wave;
                std::mem::swap(&mut w.left, &mut w.right);
                self.simulator.changed();
            }
            if ui.button("Clear").clicked() {
                self.simulator = Default::default();
            }
        });
        let sim = &mut self.simulator;
        if !sim.note.is_empty() {
            styled(ui, &sim.note, 15., HONEY);
        }
        for enemy in [true, false] {
            sim.side(ui, &mut self.art, enemy);
        }
        sim.edit(ui);
        sim.add(ui, &self.cat);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(sim.job.is_none(), primary("Run 2,000 fights"))
                .clicked()
            {
                sim.run(&self.cat);
            }
            if sim.job.is_some() {
                ui.label("Running…");
            }
            if let Some(Err(e)) = &sim.result {
                styled(ui, e, 16., HONEY);
            }
        });
        if let Some(Ok([w, t, l])) = sim.result {
            metrics(
                ui,
                &[
                    ("Win", format!("{w}%")),
                    ("Tie", format!("{t}%")),
                    ("Loss", format!("{l}%")),
                ],
            );
        }
        ui.small("One board against one board. Duos partners are left out, and some card effects are approximated. New minions start with printed values, as if nothing had improved them yet.");
        ui.add_space(8.);
        box_ui(ui, |ui| {
            tag(ui, "SHARE");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copy code").clicked() {
                    // Decoding here catches boards that a friend could not open.
                    sim.note = match board_code::encode(&sim.wave)
                        .and_then(|code| board_code::decode(&code, &self.cat).map(|_| code))
                    {
                        Ok(code) => {
                            ui.ctx().copy_text(code);
                            "Code copied".into()
                        }
                        Err(e) => e.to_string(),
                    };
                }
                ui.add(
                    egui::TextEdit::singleline(&mut sim.code)
                        .hint_text("Paste a BOB1- code")
                        .desired_width(300.),
                );
                if ui.button("Open code").clicked() {
                    match board_code::decode(&sim.code, &self.cat) {
                        Ok(w) => {
                            sim.load(w, "Opened a shared code");
                            sim.code.clear();
                        }
                        Err(e) => sim.note = e.to_string(),
                    }
                }
            });
            ui.small("Codes hold the two boards and nothing about you or the match. They leave out cards in hand, so Sneed's New Shredder cannot be shared exactly.");
        });
        if self.shot.is_some()
            && self.simulator.result.is_none()
            && !self.simulator.busy()
            && let Some((w, note)) = env::var("BOBAI_TEST_CODE")
                .ok()
                .and_then(|code| board_code::decode(&code, &self.cat).ok())
                .map(|w| (w, String::new()))
                .or_else(|| self.replay_fight())
        {
            self.simulator.load(w, note);
            self.simulator.run(&self.cat);
        }
    }
}
