//! Questions from your own games: the table, one decision, a few seconds.
use super::*;
use egui::{Key, Rect, Sense, pos2};
use mechabob::{
    drill::{self, Deck, Move, QUICK, Question, Verdict},
    planner::{self, Action, Partner},
};

/// Today's plan and the moves ranked right behind it.
type Advice = (Vec<Action>, Vec<Action>);
struct Given {
    mine: Move,
    seconds: f32,
    verdict: Verdict,
    advice: Advice,
}
/// One finished question in the current round.
struct Done {
    verdict: Verdict,
    seconds: f32,
    game: usize,
    step: usize,
    mine: String,
    best: String,
}
pub(super) struct Drill {
    deck: Deck,
    counts: Option<(usize, usize)>,
    round: Vec<Question>,
    /// Set while a question is open.
    since: Option<Instant>,
    advice: Option<mpsc::Receiver<Advice>>,
    given: Option<Given>,
    done: Vec<Done>,
}
impl Drill {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            deck: Deck::open(root),
            counts: None,
            round: vec![],
            since: None,
            advice: None,
            given: None,
            done: vec![],
        }
    }
    /// Positions in the recordings moved. Answers so far are already saved.
    pub(super) fn reload(&mut self) {
        self.counts = None;
        self.round.clear();
        self.done.clear();
        self.since = None;
        self.given = None;
    }
}
fn hero_name(s: &State) -> &str {
    s.hero.as_deref().unwrap_or("Unknown hero")
}
fn verdict_color(v: Verdict) -> Color {
    match v {
        Verdict::Match => AQUA,
        Verdict::Close | Verdict::Normal => SILVER,
        Verdict::Other => HONEY,
    }
}
fn verdict_mood(v: Verdict) -> Mood {
    match v {
        Verdict::Match => Mood::Glad,
        Verdict::Close | Verdict::Normal => Mood::Ready,
        Verdict::Other => Mood::Think,
    }
}
/// How far through the round, in the colors of the answers so far.
fn progress(ui: &mut Panel, total: usize, done: &[Done], open: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
    let gap = 4.;
    let w = (r.width() + gap) / total.max(1) as f32 - gap;
    for i in 0..total {
        let at = Rect::from_min_size(
            pos2(r.left() + i as f32 * (w + gap), r.top()),
            vec2(w, r.height()),
        );
        let color = match done.get(i) {
            Some(d) => verdict_color(d.verdict),
            None if i == done.len() && open => MUTED,
            None => LIFT,
        };
        ui.painter().rect_filled(at, 4., color);
    }
}
/// The table with a button for every move that needs no card. Returns the move
/// that was selected. A drill has larger cards and a key for each button. Elsewhere
/// `known` is the kind of move MechaBob made, and its button glows.
pub(super) fn ask(
    ui: &mut Panel,
    art: &mut Art,
    s: &State,
    title: &str,
    [you, bob]: [&[i32]; 2],
    known: Option<&str>,
) -> Option<Move> {
    let drill = known.is_none();
    let options = drill::options(s);
    let mut answer = None;
    let whole = |kind| Move::new(kind, 0).filter(|m| options.contains(m));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.), Sense::hover());
    let p = ui.painter();
    p.text(
        r.left_top() + vec2(0., 18.),
        egui::Align2::LEFT_CENTER,
        title,
        display(29.),
        CREAM,
    );
    let shopping = s.choices.is_empty();
    let help = p.layout(
        if shopping {
            "Select a card to buy it from the shop, sell it from your board or play it from your hand."
        } else {
            "Select the card you would take."
        }
        .into(),
        egui::FontId::proportional(14.5),
        MUTED,
        (r.width() - 390.).max(180.),
    );
    p.galley(r.left_top() + vec2(1., 38.), help, MUTED);
    // The same round buttons as on the practice table.
    let mut signs = vec![
        ("ROLL", "Refresh", "R", Sign::Refresh, None),
        (
            "LEVEL",
            "Upgrade",
            "U",
            Sign::Upgrade,
            s.tavern_upgrade_cost,
        ),
        ("FREEZE", "Freeze", "F", Sign::Freeze, None),
    ];
    if whole("POWER").is_some() {
        signs.push(("POWER", "Hero Power", "P", Sign::Power, None));
    }
    let end = Rect::from_min_size(pos2(r.right() - 104., r.top() + 8.), vec2(104., 40.));
    let mut x = end.left() - 48.;
    for (kind, name, key, sign, price) in signs.into_iter().rev().filter(|_| shopping) {
        let m = whole(kind);
        let c = pos2(x, r.top() + 28.);
        x -= 76.;
        let area = Rect::from_center_size(c + vec2(0., 9.), vec2(72., 66.));
        let res = ui.interact(area, ui.id().with(kind), Sense::click());
        let hot = m.is_some() && res.hovered();
        knob(
            ui.painter(),
            c,
            23.,
            sign,
            price,
            [m.is_some(), hot, known == Some(kind)],
        );
        ui.painter().text(
            c + vec2(0., 36.),
            egui::Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(13.),
            if m.is_some() { CREAM } else { MUTED },
        );
        let res = if drill { res.on_hover_text(key) } else { res };
        if res.clicked() && m.is_some() {
            answer = m;
        }
    }
    if shopping && let Some(m) = whole("END_TURN") {
        let res = ui.put(end, primary("End turn").min_size(end.size()));
        let res = if drill { res.on_hover_text("E") } else { res };
        if res.clicked() {
            answer = Some(m);
        }
    }
    ui.advance_cursor_after_rect(r);
    ui.add_space(2.);
    let tall = if drill {
        ui.clip_rect().bottom() - ui.cursor().top() - 34.
    } else {
        0.
    };
    if let Some(id) = art.table(ui, s, you, bob, tall) {
        let has = |cards: &[Card]| cards.iter().any(|c| c.entity_id == id);
        let kind = if has(&s.choices) {
            "PICK"
        } else if has(&s.shop) {
            "BUY"
        } else if has(&s.board) {
            "SELL"
        } else {
            "PLAY"
        };
        answer = Move::new(kind, id);
    }
    answer
}
impl Desk {
    fn drill_start(&mut self) {
        let d = &mut self.drill;
        d.done.clear();
        d.given = None;
        d.round = d.deck.round(&self.records, drill::today());
        self.drill_ask();
    }
    /// Opens the next question and works out today's advice meanwhile.
    fn drill_ask(&mut self) {
        let d = &mut self.drill;
        d.given = None;
        d.since = None;
        let Some(q) = d.round.get(d.done.len()) else {
            d.counts = None;
            return;
        };
        let step = self.records[q.game].1.steps[q.step].clone();
        let cat = self.cat.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let ally = step.ally_turn.map(|turn| mechabob::log::Seen {
                turn,
                board: step.ally.clone(),
                ..Default::default()
            });
            let partner = Partner::new(&step.state, &cat, ally.as_ref(), None);
            let mut others = vec![];
            let plan = planner::advise(&step.state, &cat, None, &partner, &mut others);
            let _ = tx.send((plan, others));
        });
        d.advice = Some(rx);
        d.since = Some(Instant::now());
    }
    fn drill_answer(&mut self, mine: Move) {
        let d = &mut self.drill;
        let (Some(since), None) = (d.since, &d.given) else {
            return;
        };
        let q = &d.round[d.done.len()];
        let s = &self.records[q.game].1.steps[q.step].state;
        if !drill::options(s).contains(&mine) {
            self.status = "You cannot do that here.".into();
            return;
        }
        let seconds = since.elapsed().as_secs_f32();
        // Usually long finished.
        let Some(advice) = d.advice.take().and_then(|rx| rx.recv().ok()) else {
            // Nothing to compare with, so the round goes on without it.
            let at = d.done.len();
            d.round.remove(at);
            self.status = "MechaBob has no advice for that one.".into();
            self.drill_ask();
            return;
        };
        let verdict = drill::judge(s, mine, &advice.0, &advice.1, &self.cat);
        d.deck
            .answer(&q.key, verdict.good(), seconds, drill::today());
        d.given = Some(Given {
            mine,
            seconds,
            verdict,
            advice,
        });
        self.drill_save();
    }
    fn drill_save(&mut self) {
        // Previews must not change what a player has learned.
        if self.shot.is_none()
            && let Err(e) = self.drill.deck.save()
        {
            self.status = format!("Could not save your progress · {e}");
        }
    }
    fn drill_next(&mut self) {
        let d = &mut self.drill;
        let Some(given) = d.given.take() else { return };
        let q = &d.round[d.done.len()];
        let s = &self.records[q.game].1.steps[q.step].state;
        d.done.push(Done {
            verdict: given.verdict,
            seconds: given.seconds,
            game: q.game,
            step: q.step,
            mine: given.mine.text(s),
            best: given
                .advice
                .0
                .first()
                .map_or_else(String::new, |a| a.text.clone()),
        });
        self.drill_ask();
    }
    pub(super) fn drill_keys(&mut self, ctx: &egui::Context) {
        let hit = |key| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(key));
        let go = hit(Key::Enter) || hit(Key::Space);
        if self.drill.given.is_some() {
            if go || hit(Key::ArrowRight) {
                self.drill_next();
            }
            return;
        }
        let d = &self.drill;
        let Some(q) = d.round.get(d.done.len()).filter(|_| d.since.is_some()) else {
            if go && !self.records.is_empty() {
                self.drill_start();
            }
            return;
        };
        let s = &self.records[q.game].1.steps[q.step].state;
        let (kind, cards) = if s.choices.is_empty() {
            ("BUY", &s.shop)
        } else {
            ("PICK", &s.choices)
        };
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
        ];
        let card = digits
            .into_iter()
            .zip(cards)
            .find(|(key, _)| hit(*key))
            .and_then(|(_, c)| Move::new(kind, c.entity_id));
        let word = [
            (Key::R, "ROLL"),
            (Key::U, "LEVEL"),
            (Key::F, "FREEZE"),
            (Key::P, "POWER"),
            (Key::E, "END_TURN"),
        ]
        .into_iter()
        .find(|(key, _)| hit(*key))
        .and_then(|(_, kind)| Move::new(kind, 0));
        if let Some(m) = card.or(word) {
            self.drill_answer(m);
        }
    }
    pub(super) fn drill_page(&mut self, ui: &mut Panel) {
        if self.records.is_empty() {
            if replay::empty(
                ui,
                "Your games become your training",
                "Drills ask about decisions you once made. Play a game with MechaBob running, or import the Hearthstone logs already on this computer.",
                "Import logs",
            ) {
                self.job("import");
            }
            return;
        }
        self.drill_preview();
        let d = &self.drill;
        if d.since.is_some() && d.done.len() < d.round.len() {
            self.drill_question(ui);
        } else if d.done.is_empty() {
            self.drill_door(ui);
        } else {
            self.drill_result(ui);
        }
    }
    /// The way in: what is waiting, and one button.
    fn drill_door(&mut self, ui: &mut Panel) {
        let today = drill::today();
        let d = &mut self.drill;
        let (due, new) = *d
            .counts
            .get_or_insert_with(|| d.deck.counts(&self.records, today));
        let mut start = false;
        ui.add_space(4.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 292.), Sense::hover());
        mat(ui.painter(), r);
        let p = ui.painter();
        // The questions are his. He leans on the rope while it burns.
        if r.width() > 860. {
            let foot = pos2(r.left() + 152., r.bottom() - 38.);
            bob(p, Mood::Think, foot, 196.);
        }
        p.text(
            pos2(r.center().x, r.top() + 76.),
            egui::Align2::CENTER_CENTER,
            "What would you do now?",
            display(42.),
            CREAM,
        );
        p.text(
            pos2(r.center().x, r.top() + 120.),
            egui::Align2::CENTER_CENTER,
            "Ten decisions from your own games. Answer before the rope burns down.",
            egui::FontId::proportional(16.5),
            CREAM,
        );
        rope(
            p,
            Rect::from_center_size(
                pos2(r.center().x, r.bottom() - 36.),
                vec2(r.width() - 90., 18.),
            ),
            0.72,
            if self.settings.motion {
                ui.ctx().request_repaint_after(Duration::from_millis(50));
                ui.input(|i| i.time)
            } else {
                0.
            },
        );
        let middle = pos2(r.center().x, r.top() + 178.);
        if due + new == 0 {
            p.text(
                middle,
                egui::Align2::CENTER_CENTER,
                "Nothing is due today. Come back tomorrow, or play a game.",
                egui::FontId::proportional(16.),
                HONEY,
            );
        } else {
            let button = Rect::from_center_size(middle, vec2(200., 46.));
            start = ui
                .put(button, primary("Start").min_size(vec2(200., 46.)))
                .on_hover_text("Enter")
                .clicked();
            ui.advance_cursor_after_rect(r);
        }
        ui.add_space(16.);
        metrics(
            ui,
            &[
                ("Due today", due.to_string()),
                ("Never asked", new.to_string()),
                ("Known by heart", d.deck.known().to_string()),
                ("Days in a row", d.deck.streak(today).to_string()),
            ],
        );
        ui.add_space(6.);
        ui.small("Moments that cost you a fight come first. A question you answer like MechaBob, and quickly, stays away for longer each time. MechaBob can be wrong: keep your own move and it will not ask again.");
        if start {
            self.drill_start();
        }
    }
    fn drill_question(&mut self, ui: &mut Panel) {
        let d = &self.drill;
        let q = d.round[d.done.len()].clone();
        let (_, tape) = &self.records[q.game];
        let step = &tape.steps[q.step];
        let s = &step.state;
        let since = d.since.map_or(0., |t| t.elapsed().as_secs_f32());
        progress(ui, d.round.len(), &d.done, d.given.is_none());
        ui.add_space(2.);
        let mut answer = None;
        bar_wrapped(ui, |ui| {
            if let Some(hero) = &s.hero {
                ui.label(Text::new(hero).font(display(16.)).color(CREAM));
                ui.add_space(6.);
            }
            resources(ui, s);
        });
        // The rope burns while an answer still counts as quick.
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::hover());
        let spent = d.given.as_ref().map_or(since, |g| g.seconds);
        let left = (1. - spent / QUICK).clamp(0., 1.);
        let time = if self.settings.motion && d.given.is_none() {
            ui.input(|i| i.time)
        } else {
            0.
        };
        rope(ui.painter(), r.shrink2(vec2(10., 0.)), left, time);
        if d.given.is_none() && left > 0. {
            ui.ctx().request_repaint();
        }
        ui.add_space(4.);
        let mut next = false;
        let mut keep = false;
        let mut remember = false;
        let mut open = false;
        if let Some(g) = &d.given {
            let first = g.advice.0.first();
            ui.scope(|ui| {
                let color = verdict_color(g.verdict);
                let bob = first.map_or("", |a| a.text.as_str());
                let head = match g.verdict {
                    Verdict::Match => "Same as MechaBob".to_owned(),
                    Verdict::Close => "A close call, both are fine".to_owned(),
                    Verdict::Normal => "A normal time to upgrade".to_owned(),
                    Verdict::Other => format!("MechaBob: {bob}"),
                };
                ui.horizontal(|ui| {
                    brass::head(ui, verdict_mood(g.verdict), 24.);
                    ui.label(Text::new(head).font(display(25.)).color(color));
                    ui.label(
                        Text::new(format!("{:.1} s", g.seconds))
                            .size(15.)
                            .color(if g.seconds <= QUICK { MUTED } else { HONEY }),
                    );
                });
                if let Some(a) = first
                    && !a.detail.is_empty()
                {
                    rich(ui, &a.detail);
                }
                if g.verdict == Verdict::Normal {
                    ui.small(
                        "MechaBob would wait, but many players who finish well have this Tier by now.",
                    );
                }
                ui.add_space(6.);
                let then = match tape.fights.get(&s.turn).map(String::as_str) {
                    Some("Loss") => " · lost the fight",
                    Some("Win") => " · won the fight",
                    Some("Tie") => " · tied the fight",
                    _ => "",
                };
                let gap = drill::behind(s, g.mine, &g.advice.0)
                    .filter(|n| *n > 0.05)
                    .map(|n| format!(" · {n:.1} points behind"))
                    .unwrap_or_default();
                let wide = ui.available_width() > 620.;
                ui.columns(if wide { 3 } else { 1 }, |cols| {
                    let last = cols.len() - 1;
                    for (i, (label, text, note)) in [
                        ("You now", g.mine.text(s), gap),
                        ("You in that game", step.spoken(), then.to_owned()),
                        ("MechaBob", bob.to_owned(), String::new()),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let ui = &mut cols[i.min(last)];
                        ui.vertical(|ui| {
                            ui.label(Text::new(format!("{label}{note}")).size(14.).color(MUTED));
                            styled(ui, text, 17., CREAM);
                        });
                    }
                });
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    next = ui.add(primary("Next")).on_hover_text("Enter").clicked();
                    if g.verdict == Verdict::Other {
                        keep = ui
                            .button("I still prefer mine")
                            .on_hover_text("This question will not come back")
                            .clicked();
                    }
                    remember = ui
                        .button("Remember this")
                        .on_hover_text("Write a note that comes back in the game at this moment")
                        .clicked();
                    open = ui.button("Open in Replay").clicked();
                });
            });
            let bob: Vec<i32> = first
                .map(|a| vec![a.target_entity_id, a.effect_target_entity_id])
                .unwrap_or_default();
            self.art.table(ui, s, &[g.mine.card], &bob, 0.);
            if let Some(a) = first {
                comparison(ui, &a.comparison);
            }
        } else {
            answer = ask(ui, &mut self.art, s, "Your move?", [&[], &[]], None);
            if !step.ally.is_empty() {
                section(ui, "Partner's board, last seen", |ui| {
                    self.art.row(ui, "Partner", "", &step.ally, |_| None);
                });
            }
        }
        if let Some(m) = answer {
            self.drill_answer(m);
        }
        if keep {
            self.drill.deck.settle(&q.key);
            self.drill_save();
            next = true;
        }
        if next {
            self.drill_next();
        }
        if remember {
            self.note_from(q.game, q.step);
        }
        if open {
            self.open_step(q.game, q.step);
        }
    }
    /// The end of a round. The misses are the part worth keeping.
    fn drill_result(&mut self, ui: &mut Panel) {
        let done = &self.drill.done;
        progress(ui, done.len(), done, false);
        ui.add_space(6.);
        let good = done.iter().filter(|d| d.verdict.good()).count();
        let mut times = done.iter().map(|d| d.seconds).collect::<Vec<_>>();
        times.sort_by(f32::total_cmp);
        let middle = times[times.len() / 2];
        let mut again = false;
        let mut open = None;
        ui.scope(|ui| {
            ui.add_space(10.);
            ui.vertical_centered(|ui| {
                let mood = match good * 10 / done.len().max(1) {
                    7.. => Mood::Glad,
                    4..=6 => Mood::Ready,
                    _ => Mood::Sorry,
                };
                let (r, _) = ui.allocate_exact_size(vec2(200., 132.), Sense::hover());
                bob(ui.painter(), mood, r.center_bottom(), 132.);
                ui.label(
                    Text::new(format!("{good} of {}", done.len()))
                        .font(display(54.))
                        .color(AQUA),
                );
                ui.label(Text::new("in line with MechaBob or normal timing").color(MUTED));
                ui.label(Text::new(format!("Typical answer in {middle:.1} seconds")).color(CREAM));
                ui.add_space(10.);
                again = ui
                    .add(primary("Ten more").min_size(vec2(180., 40.)))
                    .on_hover_text("Enter")
                    .clicked();
            });
            ui.add_space(6.);
        });
        let missed = done
            .iter()
            .filter(|d| !d.verdict.good())
            .collect::<Vec<_>>();
        if !missed.is_empty() {
            ui.columns(3, |cols| {
                heading(&mut cols[0], "These come back tomorrow");
                for (ui, who) in cols[1..].iter_mut().zip(["You", "MechaBob"]) {
                    ui.add_space(4.);
                    ui.label(Text::new(who).color(MUTED));
                }
            });
            for d in missed {
                let s = &self.records[d.game].1.steps[d.step].state;
                ui.columns(3, |cols| {
                    let text = format!("{}, turn {}", hero_name(s), s.turn);
                    if link_button(&mut cols[0], text)
                        .on_hover_text("Open in Replay")
                        .clicked()
                    {
                        open = Some((d.game, d.step));
                    }
                    for (ui, what) in cols[1..].iter_mut().zip([&d.mine, &d.best]) {
                        ui.add_space(7.);
                        styled(ui, what, 16., CREAM);
                    }
                });
            }
        }
        if again {
            self.drill_start();
        }
        if let Some((game, step)) = open {
            self.open_step(game, step);
        }
    }
    /// Offline previews can ask for every state of this page.
    fn drill_preview(&mut self) {
        if self.shot.is_none() || self.drill.since.is_some() || !self.drill.done.is_empty() {
            return;
        }
        let want = env::var("BOBAI_TEST_DRILL").unwrap_or_default();
        if want.is_empty() {
            return;
        }
        self.drill_start();
        let rounds = match want.as_str() {
            "ask" => 0,
            "answer" => 1,
            _ => self.drill.round.len(),
        };
        for i in 0..rounds {
            let q = &self.drill.round[i];
            let step = &self.records[q.game].1.steps[q.step];
            let options = drill::options(&step.state);
            let (kind, card) = if i % 3 == 0 && want != "answer" {
                (step.action.as_str(), step.played)
            } else {
                (step.kind.as_str(), step.recommended)
            };
            let m = Move::new(kind, card).filter(|m| options.contains(m));
            self.drill_answer(m.unwrap_or(options[0]));
            if want != "answer" {
                self.drill_next();
            }
        }
    }
}
