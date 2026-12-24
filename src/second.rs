//! A second opinion on the next move.
//!
//! The planner scores the end of this turn. This plays the position forward in
//! the practice engine instead: this turn and the next with the same luck for
//! every option, and then compares the boards. That takes too long for a panel
//! that has to answer at once, so a thread of its own does the thinking.
use crate::{
    game::{
        bots::{Brain, Plan, Planner},
        engine::Act,
        rules::Rules,
        state::{Player, observe},
    },
    model::{Card, Catalog, State},
    planner::{self, Action},
};
use std::{
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// Strength is counted in logarithms of the board, one for each turn. In
/// simulated games 0.3 to 1.0 gave the usual upgrades and no weaker play.
const NUDGE: f64 = 0.5;
/// Pairs of futures to tell two moves apart.
const TRIES: usize = 24;
/// A smaller gain is not worth interrupting for.
const WORTH: f64 = 0.03;
/// Rarely needed. The shop does not wait for a perfect answer.
const LIMIT: Duration = Duration::from_millis(3500);

/// What looking ahead says about the move the advisor proposes.
#[derive(Clone, Debug)]
pub enum Second {
    Thinking,
    /// The same move, or one the plan makes later this turn.
    Same,
    /// Another move, but nothing much depends on it.
    Close,
    Other {
        action: Box<Action>,
        art: String,
        /// How much stronger the coming boards get, in percent.
        gain: Option<i32>,
    },
    /// The engine does not know a card on the table.
    Unsure(String),
}

/// A position the engine can play from. Shops of the Timewarped Tavern, heroes
/// and Solo games were never measured, so they get no second opinion.
pub fn fits(s: &State) -> bool {
    let choosing = !s.choices.is_empty();
    s.mode == "duos"
        && s.turn > 0
        && !s.alternate
        && (s.phase == "recruit" || s.phase == "pick" && choosing)
        && s.choices.iter().all(|c| c.card_type != "HERO")
}
/// The position as the log shows it, and cards the engine has never heard of.
fn position(s: &State, rules: &Rules) -> (Player, Vec<String>) {
    let (mut me, unknown) = observe(s, rules, None);
    if s.hero_power_used {
        me.powered = 99
    }
    if let Some(cost) = s.refresh_cost {
        me.refresh_cost = cost
    }
    for u in &mut me.board {
        u.used = s.get(u.uid).is_some_and(|c| !c.active)
    }
    (me, unknown)
}
/// The planner's move in the engine's words.
fn act(a: &Action, s: &State) -> Option<Act> {
    let (id, aim) = (a.target_entity_id, a.effect_target_entity_id);
    Some(match a.kind {
        "BUY" => Act::Buy(id),
        "PLAY" => Act::Play(id, aim, s.board.len() + 1),
        "SELL" => Act::Sell(id),
        "PASS" => Act::Pass(id),
        "PICK" => Act::Pick(id),
        "ROLL" => Act::Roll,
        "LEVEL" => Act::Level,
        "ACTIVATE" => Act::Activate(id, aim),
        "POWER" => Act::Power(aim),
        _ => return None,
    })
}
/// The engine's move in the planner's words.
fn words(act: Act, s: &State) -> Option<Action> {
    let plain = |kind, text: &str, cost| Action {
        kind,
        cost,
        text: text.into(),
        ..Default::default()
    };
    let aimed = |kind, id, cost, aim| {
        let mut a = planner::action(kind, s.get(id)?, cost);
        if let Some(c) = s.get(aim) {
            planner::target(&mut a, c)
        }
        Some(a)
    };
    match act {
        Act::Buy(n) => aimed("BUY", n, s.get(n)?.cost, 0),
        Act::Play(n, 0, at) => {
            // A Magnetic minion joins the Mech whose place it takes.
            let host = at.checked_sub(1).and_then(|i| s.board.get(i));
            aimed("PLAY", n, 0, host.map_or(0, |c| c.entity_id))
        }
        Act::Play(n, aim, _) => aimed("PLAY", n, 0, aim),
        Act::Sell(n) => aimed("SELL", n, -1, 0),
        Act::Pass(n) => aimed("PASS", n, 1, 0),
        Act::Pick(n) => aimed("PICK", n, 0, 0),
        Act::Activate(n, aim) => aimed("ACTIVATE", n, s.get(n)?.cost, aim),
        Act::Roll => Some(plain("ROLL", "Refresh", planner::refresh_price(s))),
        Act::Level => Some(plain("LEVEL", "Upgrade Tavern", s.tavern_upgrade_cost?)),
        Act::Power(aim) => {
            let p = s.hero_power.as_ref()?;
            let mut a = plain("POWER", &format!("Use {}", p.name), p.cost);
            a.target_entity_id = p.entity_id;
            if let Some(c) = s.get(aim) {
                planner::target(&mut a, c)
            }
            Some(a)
        }
        Act::Freeze | Act::Move(..) | Act::Second(_) => None,
    }
}
/// Does this step do the same thing? Copies of a card are as good as each other.
fn alike(act: Option<Act>, a: &Action, s: &State) -> bool {
    let same = |id: i32| {
        id == a.target_entity_id
            || (s.get(id).zip(s.get(a.target_entity_id)))
                .is_some_and(|(x, y)| x.name == y.name && x.golden == y.golden)
    };
    match act {
        None => matches!(a.kind, "END_TURN" | "FREEZE"),
        Some(Act::Buy(n)) => a.kind == "BUY" && same(n),
        Some(Act::Play(n, ..)) => a.kind == "PLAY" && same(n),
        Some(Act::Sell(n)) => a.kind == "SELL" && same(n),
        Some(Act::Pass(n)) => a.kind == "PASS" && same(n),
        Some(Act::Pick(n)) => a.kind == "PICK" && same(n),
        Some(Act::Activate(n, _)) => a.kind == "ACTIVATE" && same(n),
        Some(Act::Roll) => a.kind == "ROLL",
        Some(Act::Level) => a.kind == "LEVEL",
        Some(Act::Power(_)) => a.kind == "POWER",
        Some(Act::Freeze | Act::Move(..) | Act::Second(_)) => false,
    }
}
/// Thinks the position through. `plan` is what the advisor would do.
pub fn consider(
    s: &State,
    ally: &[Card],
    plan: &[Action],
    cat: &Catalog,
    rules: &Rules,
    stop: &AtomicBool,
) -> Second {
    let (me, unknown) = position(s, rules);
    if let Some(name) = unknown.into_iter().next() {
        return Second::Unsure(name);
    }
    let mate = State {
        board: ally.to_vec(),
        ..Default::default()
    };
    let (mate, _) = observe(&mate, rules, None);
    // The same position always gets the same answer.
    let mut brain = Planner::new(cat, Plan::default(), 7)
        .nudge(NUDGE)
        .until(Instant::now() + LIMIT)
        .stop(stop);
    let best = brain.act(rules, &me, &mate);
    if plan.iter().any(|a| alike(best, a, s)) {
        return Second::Same;
    }
    let Some(action) = best.and_then(|b| words(b, s)) else {
        // Doing nothing is no advice: the player can end the turn anyway.
        return Second::Close;
    };
    let mine = plan.first().and_then(|a| act(a, s));
    let upgrade = [best, mine].contains(&Some(Act::Level));
    let mut gain = None;
    // Without a plan, or with one that ends the turn, the choice is to do nothing.
    if mine.is_some() || plan.first().is_none_or(|a| alike(None, a, s)) {
        let mut brain = brain.until(Instant::now() + LIMIT / 2);
        if let Some((lead, doubt)) = brain.lead(rules, &me, [best, mine], TRIES) {
            if lead < WORTH || lead < 2. * doubt {
                return Second::Close;
            }
            // The points for an upgrade are not a stronger board.
            gain = (!upgrade).then(|| (lead.exp_m1() * 100.).round() as i32);
        }
    }
    Second::Other {
        art: s
            .get(action.target_entity_id)
            .map_or_else(String::new, |c| c.card_id.clone()),
        action: Box::new(action),
        gain,
    }
}

struct Job {
    key: String,
    state: State,
    ally: Vec<Card>,
    plan: Vec<Action>,
}
/// Where the newest question waits. An older one is not worth an answer.
#[derive(Default)]
struct Desk {
    job: Mutex<Option<Job>>,
    bell: Condvar,
    stop: AtomicBool,
    closed: AtomicBool,
}
/// Answers questions on a thread of its own.
pub struct Thinker {
    desk: Arc<Desk>,
    answers: mpsc::Receiver<(String, Second)>,
    asked: String,
    answer: Option<Second>,
}
impl Thinker {
    /// `ring` is called when there is an answer to collect.
    pub fn new(cat: Arc<Catalog>, ring: impl Fn() + Send + 'static) -> Self {
        let desk = Arc::new(Desk::default());
        let (tell, answers) = mpsc::channel();
        let seat = desk.clone();
        thread::spawn(move || {
            let rules = Rules::new(&cat);
            // Never more than a few cores: the game needs the others.
            let cores = thread::available_parallelism().map_or(2, |n| n.get());
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads((cores / 3).clamp(1, 4))
                .build();
            loop {
                let job = {
                    let mut job = seat.job.lock().unwrap_or_else(PoisonError::into_inner);
                    loop {
                        if seat.closed.load(Ordering::Relaxed) {
                            return;
                        }
                        if let Some(job) = job.take() {
                            seat.stop.store(false, Ordering::Relaxed);
                            break job;
                        }
                        job = (seat.bell.wait(job)).unwrap_or_else(PoisonError::into_inner)
                    }
                };
                let think = || consider(&job.state, &job.ally, &job.plan, &cat, &rules, &seat.stop);
                let answer = match &pool {
                    Ok(pool) => pool.install(think),
                    Err(_) => think(),
                };
                if seat.stop.load(Ordering::Relaxed) {
                    continue;
                }
                if tell.send((job.key, answer)).is_err() {
                    return;
                }
                ring()
            }
        });
        Self {
            desk,
            answers,
            asked: String::new(),
            answer: None,
        }
    }
    /// Still thinking about the last question.
    pub fn busy(&self) -> bool {
        !self.asked.is_empty() && self.answer.is_none()
    }
    /// Is there an answer that nobody has seen yet?
    pub fn poll(&mut self) -> bool {
        let mut news = false;
        while let Ok((key, answer)) = self.answers.try_recv() {
            if key == self.asked {
                self.answer = Some(answer);
                news = true
            }
        }
        news
    }
    /// The answer so far. Asking about the same position again costs nothing.
    pub fn ask(&mut self, s: &State, ally: &[Card], plan: &[Action]) -> Option<Second> {
        if !fits(s) {
            self.rest();
            return None;
        }
        let key = key(s, ally, plan);
        if key != self.asked {
            self.answer = None;
            let job = Job {
                key: key.clone(),
                state: s.clone(),
                ally: ally.to_vec(),
                plan: plan.to_vec(),
            };
            self.asked = key;
            self.put(Some(job))
        }
        self.poll();
        Some(self.answer.clone().unwrap_or(Second::Thinking))
    }
    /// Stops thinking.
    pub fn rest(&mut self) {
        if !self.asked.is_empty() {
            self.asked.clear();
            self.answer = None;
            self.put(None)
        }
    }
    fn put(&self, job: Option<Job>) {
        let mut slot = (self.desk.job.lock()).unwrap_or_else(PoisonError::into_inner);
        self.desk.stop.store(true, Ordering::Relaxed);
        *slot = job;
        self.desk.bell.notify_one()
    }
}
impl Drop for Thinker {
    fn drop(&mut self) {
        self.desk.closed.store(true, Ordering::Relaxed);
        self.put(None)
    }
}
/// Everything the answer depends on, and nothing that changes by itself.
fn key(s: &State, ally: &[Card], plan: &[Action]) -> String {
    let mut s = s.clone();
    s.opponent_board.clear();
    s.scouted_copies.clear();
    s.stat_growth.clear();
    s.observed_tribes.clear();
    (s.next, s.next_partner) = (0, 0);
    let plan: Vec<_> = plan
        .iter()
        .map(|a| (a.kind, a.target_entity_id, a.effect_target_entity_id))
        .collect();
    serde_json::to_string(&(s, ally, plan)).unwrap_or_default()
}
