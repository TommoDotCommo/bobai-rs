//! Moves the player flagged, and what to look at in the first games.
use super::*;
use egui::{Align, Align2, FontId, Layout, Sense, pos2};
use mechabob::{
    drill::Move,
    flags::{Book, CHECKS, Check, Flag, LONGEST, Tally, VERSION},
    planner::Action,
    second,
};

pub(super) struct Flags {
    book: Book,
    tab: usize,
    /// The flag whose table is on the page.
    open: Option<String>,
    /// Nobody chose one yet, so the page opens the first that needs an answer.
    fresh: bool,
    /// The recorded decision behind each flag. Empty until someone looks.
    found: Option<Vec<Option<(usize, usize)>>>,
    /// The flag removed last, and where it was.
    gone: Option<(usize, Flag)>,
    /// Typing that is not in the file yet.
    typed: Option<Instant>,
}
impl Flags {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            book: Book::open(root),
            tab: usize::from(env::var_os("BOBAI_TEST_CHECKS").is_some()),
            open: None,
            fresh: true,
            found: None,
            gone: None,
            typed: None,
        }
    }
    pub(super) fn has(&self, s: &State) -> bool {
        self.book.at(s).is_some()
    }
    /// The recordings changed, so every flag has to be looked up again.
    pub(super) fn reload(&mut self) {
        self.found = None;
    }
}
impl Drop for Flags {
    /// The window closed in the middle of a word.
    fn drop(&mut self) {
        if self.typed.is_some() {
            let _ = self.book.save();
        }
    }
}
/// One opinion about the position.
fn said(ui: &mut Panel, who: &str, what: &str, color: Color) {
    // Columns stretch every line of a longer text. A plain one does not.
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.;
        tag(ui, who);
        styled(ui, what, 18., color);
    });
}
/// A box to tick on paper. Returns true when it was selected.
fn mark(ui: &mut Panel, on: bool, name: &str, bad: bool) -> bool {
    let font = FontId::proportional(15.);
    let text = ui.painter().layout_no_wrap(name.into(), font, PEN);
    let size = vec2(text.size().x + 32., 30.);
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    if res.hovered() {
        p.rect_filled(r, 4., Color::from_rgb(222, 196, 150));
    }
    let pen = egui::Stroke::new(1.6_f32, PEN);
    let c = pos2(r.left() + 13., r.center().y);
    let square = egui::Rect::from_center_size(c, vec2(15., 15.));
    p.rect_stroke(square, 2., pen, egui::StrokeKind::Inside);
    if on {
        // Ink dark enough for paper.
        let ink = if bad {
            Color::from_rgb(166, 38, 36)
        } else {
            Color::from_rgb(20, 104, 74)
        };
        let ink = egui::Stroke::new(3.0_f32, ink);
        let lines: [[(f32, f32); 2]; 2] = if bad {
            [[(-5., -5.), (5., 5.)], [(5., -5.), (-5., 5.)]]
        } else {
            [[(-5., 0.), (-1., 5.)], [(-1., 5.), (7., -8.)]]
        };
        for line in lines {
            p.line_segment(line.map(|(x, y)| c + vec2(x, y)), ink);
        }
    }
    p.galley(
        pos2(r.left() + 27., r.center().y - text.size().y / 2.),
        text,
        PEN,
    );
    res.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, name));
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
impl Desk {
    fn keep_flags(&mut self) {
        self.flags.typed = None;
        if let Err(e) = self.flags.book.save() {
            self.status = format!("Could not save your flags · {e}");
        }
    }
    /// Writes down what was typed, after a pause.
    pub(super) fn settle_flags(&mut self) {
        let pause = Duration::from_millis(700);
        if self.flags.typed.is_some_and(|at| at.elapsed() > pause) {
            self.keep_flags();
        }
    }
    /// Follows the file and the recordings. Call it before showing a flag.
    pub(super) fn sync_flags(&mut self) {
        // Reading the file again would undo what is being typed.
        if self.flags.typed.is_none() && self.flags.book.refresh() {
            self.flags.found = None;
        }
        if self.flags.found.is_some() {
            return;
        }
        let mut news = false;
        let found = (self.flags.book.flags.iter_mut())
            .map(|flag| {
                let at = flag.find(&self.records)?;
                news |= flag.learn(&self.records[at.0].1.steps[at.1]);
                Some(at)
            })
            .collect();
        self.flags.found = Some(found);
        if news {
            self.keep_flags();
        }
    }
    /// Flags that still need a better move.
    pub(super) fn flags_waiting(&mut self) -> usize {
        self.sync_flags();
        self.flags.book.open_flags()
    }
    /// One line on the first page while flags wait for an answer.
    pub(super) fn flags_hint(&mut self, ui: &mut Panel) {
        let n = self.flags_waiting();
        if n == 0 {
            return;
        }
        ui.add_space(4.);
        bar_wrapped(ui, |ui| {
            let text = match n {
                1 => "One flagged move needs your answer".to_owned(),
                n => format!("{n} flagged moves need your answer"),
            };
            ui.label(Text::new(text).size(17.).color(CREAM));
            if ui.button("Open flags").clicked() {
                self.page = FLAGS;
                self.flags.tab = 0;
            }
        });
    }
    /// Flags a recorded decision, or shows the flag it already has.
    pub(super) fn flag_step(&mut self, game: usize, step: usize) {
        self.sync_flags();
        let (_, tape) = &self.records[game];
        let x = &tape.steps[step];
        let book = &mut self.flags.book;
        if book.at(&x.state).is_none() {
            let version = if tape.engine.is_empty() {
                "unknown"
            } else {
                &tape.engine
            };
            let flag = Flag::from_step(x, version, &guides::date());
            if let Err(e) = book.toggle(flag) {
                self.status = format!("Could not save the flag · {e}");
                return;
            }
            self.flags.found = None;
            self.status = "Flagged. It waits under Flags.".into();
        } else {
            self.flags.open = book.at(&x.state).map(|i| book.flags[i].id());
            self.flags.tab = 0;
            self.page = FLAGS;
        }
    }
    /// Asks for the second opinion on one flag after the other.
    fn think_about_flags(&mut self, ctx: &egui::Context) {
        // A running game needs the processor more.
        if self.snapshot.1.is_some() {
            return;
        }
        let next = self.flags.book.flags.iter().position(|f| {
            second::fits(&f.state) && f.ahead.as_ref().is_none_or(|a| a.version != VERSION)
        });
        let Some(i) = next else { return };
        let flag = self.flags.book.flags[i].clone();
        let answer = self.second(ctx, &flag.state, &flag.ally, &flag.actions());
        if let Some(ahead) = answer.as_ref().and_then(mechabob::flags::Ahead::of) {
            self.flags.book.flags[i].ahead = Some(ahead);
            self.keep_flags();
        }
    }
    pub(super) fn flags_page(&mut self, ui: &mut Panel) {
        self.sync_flags();
        if let Some(i) = tabs(ui, &["Flagged moves", "First games"], self.flags.tab) {
            self.flags.tab = i;
        }
        if self.flags.tab == 1 {
            return self.first_games(ui);
        }
        self.removed_flag(ui);
        if self.flags.book.flags.is_empty() {
            if replay::empty(
                ui,
                "No flagged moves",
                "Press Ctrl+Shift+W in Hearthstone when MechaBob is wrong, or select the flag beside its next move. The position waits here until you have time to say what was better.",
                if self.records.is_empty() {
                    ""
                } else {
                    "Flag a move in a replay"
                },
            ) {
                self.page = REPLAY;
            }
            return;
        }
        self.think_about_flags(ui.ctx());
        self.flags_summary(ui);
        ui.add_space(4.);
        let ids: Vec<_> = self.flags.book.flags.iter().map(Flag::id).collect();
        if std::mem::take(&mut self.flags.fresh) && self.flags.open.is_none() {
            let flags = &self.flags.book.flags;
            self.flags.open = flags.iter().find(|f| f.answer().is_none()).map(Flag::id);
        }
        for (i, id) in ids.into_iter().enumerate() {
            let open = self.flags.open.as_ref() == Some(&id);
            if self.flag_row(ui, i, open) {
                self.flags.open = (!open).then(|| id.clone());
            }
            if open {
                ui.push_id(&id, |ui| self.flag_table(ui, i));
                ui.add_space(14.);
            }
            // One of them was just removed.
            if self.flags.found.is_none() {
                break;
            }
        }
    }
    fn removed_flag(&mut self, ui: &mut Panel) {
        let Some((at, flag)) = self.flags.gone.clone() else {
            return;
        };
        bar_wrapped(ui, |ui| {
            ui.label(format!("Removed the flag from turn {}", flag.state.turn));
            if ui.button("Undo").clicked() {
                let flags = &mut self.flags.book.flags;
                flags.insert(at.min(flags.len()), flag);
                self.flags.gone = None;
                self.flags.found = None;
                self.keep_flags();
            }
        });
    }
    fn flags_summary(&mut self, ui: &mut Panel) {
        let flags = &self.flags.book.flags;
        let tally = Tally::of(flags);
        let left = flags.len() - tally.answered;
        bar_wrapped(ui, |ui| {
            let text = match (left, tally.judged) {
                (0, 0) => "Every flag has a better move.".to_owned(),
                (1, _) => "One flag needs a better move from you.".to_owned(),
                (n, _) if n > 0 => format!("{n} flags need a better move from you."),
                (_, n) => format!(
                    "Looking ahead finds your better move in {} of {n} flags.",
                    tally.ahead
                ),
            };
            ui.label(Text::new(text).size(17.).color(CREAM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("Copy all as text")
                    .on_hover_text("Positions, advice and your answers. No names of players.")
                    .clicked()
                {
                    let all: Vec<_> = flags.iter().map(Flag::report).collect();
                    ui.ctx().copy_text(all.join("\n"));
                    self.status = "Copied".into();
                }
            });
        });
    }
    /// One flag on one line: where, what MechaBob said and what was better.
    fn flag_row(&mut self, ui: &mut Panel, i: usize, open: bool) -> bool {
        let flag = &self.flags.book.flags[i];
        let s = &flag.state;
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::click());
        let how = if open { 1. } else { 0.7 };
        let p = ui.painter();
        if open || res.hovered() {
            p.rect_filled(r, 8., SURFACE.gamma_multiply(how));
        }
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            egui::Stroke::new(1.0_f32, EDGE_LINE.gamma_multiply(0.7)),
        );
        if let Some(id) = &s.hero_card_id {
            let c = pos2(r.left() + 28., r.center().y);
            self.art.medal(ui, id, c, vec2(19., 22.), open);
        }
        let columns = [0.32, 0.34, 0.34];
        let mut x = r.left() + 58.;
        let room = r.width() - 58.;
        let hero = s.hero.as_deref().unwrap_or("Choosing a hero");
        let bob = flag.plan.first().map_or("", |a| a.text.as_str());
        let better = flag.answer().map(|m| m.text(s));
        let asking = better.is_none();
        let cells = [
            (format!("Turn {}", s.turn), CREAM, hero.to_owned()),
            (bob.replace('→', "on"), SPARK, "MechaBob".to_owned()),
            (
                better.unwrap_or_else(|| "What was better?".into()),
                if asking { HONEY } else { CREAM },
                if asking { "Your answer" } else { "Better" }.into(),
            ),
        ];
        for ((text, color, below), part) in cells.into_iter().zip(columns) {
            let wide = room * part - 14.;
            let font = FontId::proportional(17.);
            let p = ui.painter();
            p.text(
                pos2(x, r.center().y - 10.),
                Align2::LEFT_CENTER,
                fit(ui, &text, font.clone(), wide),
                font,
                color,
            );
            let font = FontId::proportional(14.);
            p.text(
                pos2(x, r.center().y + 12.),
                Align2::LEFT_CENTER,
                fit(ui, &below, font.clone(), wide),
                font,
                MUTED,
            );
            x += room * part;
        }
        res.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }
    /// The position itself, every opinion about it and the player's answer.
    fn flag_table(&mut self, ui: &mut Panel, i: usize) {
        let flag = self.flags.book.flags[i].clone();
        let s = &flag.state;
        let answer = flag.answer();
        let mut better = None;
        let mut typed = false;
        let (mut open, mut remove) = (false, false);
        let found = (self.flags.found.as_ref()).and_then(|f| f.get(i).copied().flatten());
        ui.add_space(8.);
        bar_wrapped(ui, |ui| {
            resources(ui, s);
            let facts = format!("{}, v{}", when(&flag.when), flag.version);
            ui.label(Text::new(facts).size(14.).color(MUTED));
        });
        ui.add_space(4.);
        let today = (flag.version != VERSION).then(|| {
            let id = ui.id().with("today");
            ui.data_mut(|d| d.get_temp::<Vec<Action>>(id))
                .unwrap_or_else(|| {
                    let plan = flag.today(&self.cat);
                    ui.data_mut(|d| d.insert_temp(id, plan.clone()));
                    plan
                })
        });
        let mut views = vec![];
        let bob = flag.plan.first();
        views.push(("MechaBob said", bob.map_or("", |a| &a.text), SPARK));
        if let Some(a) = today.as_ref().and_then(|p| p.first()) {
            views.push(("MechaBob says now", &a.text, SPARK));
        }
        let ahead = match &flag.ahead {
            Some(a) => a.text(),
            None if !second::fits(s) => "Has no opinion here".into(),
            None if self.snapshot.1.is_some() => "Waits until your game is over".into(),
            None => "Looking ahead…".into(),
        };
        let sure = flag.ahead.as_ref().is_some_and(|a| a.unsure.is_empty());
        let tone = if sure { SPARK } else { MUTED };
        views.push(("Looking ahead", &ahead, tone));
        let mine = answer.map(|m| m.text(s));
        let who = match (&flag.better, &mine) {
            (None, Some(_)) => "Better, as you played it",
            _ => "Better",
        };
        let mine = mine.as_deref().unwrap_or("Your answer is missing");
        let tone = if answer.is_some() { CREAM } else { HONEY };
        views.push((who, mine, tone));
        let wide = ui.available_width() > 640.;
        ui.columns(if wide { views.len() } else { 2 }, |cols| {
            let n = cols.len();
            for (k, (who, what, color)) in views.into_iter().enumerate() {
                said(&mut cols[k % n], who, what, color);
            }
        });
        ui.add_space(8.);
        let you = answer.map_or(0, |m| m.card);
        let aims = bob.map_or([0; 2], |a| [a.card, a.aim]);
        let kind = Some(bob.map_or("", |a| &a.kind));
        let title = "What was better?";
        if let Some(m) = drill_page::ask(ui, &mut self.art, s, title, [&[you], &aims], kind) {
            better = Some(m);
        }
        bar_wrapped(ui, |ui| {
            // A click on your hand means playing the card. In Duos it can go
            // to the partner instead.
            if let Some(m) = answer.filter(|m| m.kind == "PLAY")
                && s.mode == "duos"
                && s.get(m.card).is_some_and(|c| c.passable)
                && ui.button("Pass it instead").clicked()
            {
                better = Move::new("PASS", m.card);
            }
            let note = &mut self.flags.book.flags[i].note;
            let field = ui.add(
                egui::TextEdit::singleline(note)
                    .hint_text("Why? In your own words, if you like")
                    .char_limit(LONGEST)
                    .margin(egui::Margin::symmetric(10, 7))
                    .desired_width((ui.available_width() - 330.).clamp(220., 560.)),
            );
            typed = field.changed();
            open = found.is_some() && ui.button("Open in Replay").clicked();
            if ui
                .button("Copy as text")
                .on_hover_text("For a bug report. It has no names of players.")
                .clicked()
            {
                ui.ctx().copy_text(flag.report());
                self.status = "Copied".into();
            }
            remove = ui.button("Remove").clicked();
        });
        if !flag.ally.is_empty() {
            section(ui, "Partner's board, last seen", |ui| {
                self.art.row(ui, "Partner", "", &flag.ally, |_| None);
            });
        }
        if typed {
            self.flags.typed = Some(Instant::now());
        }
        if let Some(m) = better {
            self.flags.book.flags[i].better = Some((m.kind.into(), m.card));
            self.keep_flags();
        }
        if remove {
            let flag = self.flags.book.flags.remove(i);
            self.flags.gone = Some((i, flag));
            self.flags.found = None;
            self.keep_flags();
        }
        if let Some((game, step)) = found.filter(|_| open) {
            self.open_step(game, step);
        }
    }
    /// What only a real game can show.
    fn first_games(&mut self, ui: &mut Panel) {
        let book = &mut self.flags.book;
        let done = CHECKS
            .iter()
            .filter(|c| book.checks.contains_key(c.id))
            .count();
        let mut changed = false;
        let mut typed = false;
        let mut copy = false;
        bar_wrapped(ui, |ui| {
            let text = match done {
                0 => "Recordings cannot show how these feel. Play a game or two, then tick what you saw.".to_owned(),
                n if n == CHECKS.len() => "All checked. Thank you!".to_owned(),
                n => format!("{n} of {} checked", CHECKS.len()),
            };
            ui.label(Text::new(text).size(16.).color(CREAM));
            if done > 0 {
                copy = ui
                    .button("Copy the results")
                    .on_hover_text("As text, for a report")
                    .clicked();
            }
        });
        ui.add_space(4.);
        let mut rehearse = false;
        bar_wrapped(ui, |ui| {
            let text = "No time for a game? A rehearsal plays your last one again with the overlay on top. Only a real game shows whether the marks fit and Hearthstone stays smooth.";
            rehearse = ui
                .button("Rehearse the last game")
                .on_hover_text("In its own window. Nothing you change there is saved, except flags")
                .clicked();
            ui.label(Text::new(text).color(MUTED));
        });
        ui.add_space(6.);
        paper(ui, |ui| {
            for (i, item) in CHECKS.iter().enumerate() {
                if i > 0 {
                    let (line, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 5.), Sense::hover());
                    ui.painter().line_segment(
                        [line.left_center(), line.right_center()],
                        egui::Stroke::new(1.0_f32, Color::from_rgb(206, 176, 132)),
                    );
                }
                let state = book.checks.get(item.id).map(|c| c.problem);
                ui.horizontal(|ui| {
                    let room = ui.available_width() - 210.;
                    ui.vertical(|ui| {
                        ui.set_width(room);
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.label(Text::new(item.title).font(display(18.)));
                        ui.label(Text::new(item.detail).size(14.5));
                    });
                    for (name, bad) in [("Works", false), ("Problem", true)] {
                        let on = state == Some(bad);
                        if mark(ui, on, name, bad) {
                            if on {
                                book.checks.remove(item.id);
                            } else {
                                let check = book.checks.entry(item.id.into()).or_default();
                                check.problem = bad;
                                check.version = VERSION.into();
                            }
                            changed = true;
                        }
                    }
                });
                if let Some(Check {
                    problem: true,
                    note,
                    ..
                }) = book.checks.get_mut(item.id)
                {
                    ui.scope(|ui| {
                        ui.visuals_mut().extreme_bg_color = Color::from_rgb(250, 238, 212);
                        let hint = Text::new("What happened?").color(Color::from_rgb(120, 92, 74));
                        typed |= ui
                            .add(
                                egui::TextEdit::singleline(note)
                                    .hint_text(hint)
                                    .char_limit(LONGEST)
                                    .margin(egui::Margin::symmetric(10, 6))
                                    .desired_width(f32::INFINITY),
                            )
                            .changed();
                    });
                }
            }
        });
        if copy {
            ui.ctx().copy_text(book.findings());
            self.status = "Copied".into();
        }
        if typed {
            self.flags.typed = Some(Instant::now());
        }
        if changed {
            self.keep_flags();
        }
        if rehearse {
            self.rehearse_last();
        }
    }
}
