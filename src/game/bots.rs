//! Computer players for `lobby`.
//!
//! None of them learns anything, unlike `learn::Learner`. `Random` and `Greedy` show whether the engine
//! holds up, and `Planner` looks several turns ahead.
use super::{
    engine::*,
    lobby::{Table, seen},
    play::{self, Dice},
    power,
    rules::{CardDef, Rules},
    script::*,
    state::*,
};
use crate::{combat, model::Catalog, pace};
use rand::{Rng, SeedableRng, rngs::StdRng};
use rayon::prelude::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

pub trait Brain {
    /// The next action, or nothing to end the turn.
    fn act(&mut self, rules: &Rules, me: &Player, partner: &Player) -> Option<Act>;
    /// The scoreboard, shown before every turn.
    fn table(&mut self, _: &Table) {}
}

/// Tries things at random.
pub struct Random(Dice);
impl Random {
    pub fn new(seed: u64) -> Self {
        Self(Dice::new(seed))
    }
}
impl Brain for Random {
    fn act(&mut self, rules: &Rules, me: &Player, _: &Player) -> Option<Act> {
        if me.choices.is_empty() && self.0.pick(20) == 0 {
            return None;
        }
        let options = play::actions(rules, me);
        Some(options[self.0.pick(options.len())])
    }
}

/// Earliest turn to leave each tier. Close to the pace of recorded games.
const LEVEL_FROM: [i32; 7] = [0, 2, 5, 7, 9, 11, 99];
/// What one Gold is worth in points. One point is one Attack or Health.
const GOLD: f64 = 2.;
/// Points per tier for every effect that works as long as its minion stays.
const ENGINE: f64 = 2.;
/// How many future turns an end-of-turn effect counts for.
const AHEAD: f64 = 3.;

/// Dice for guessing what comes next. Every card is equally likely.
#[derive(Clone)]
pub struct Guess(StdRng);
impl Chance for Guess {
    fn pick(&mut self, n: usize) -> usize {
        if n < 2 { 0 } else { self.0.gen_range(0..n) }
    }
    fn card(&mut self, options: &[Id], _: Place) -> Option<Id> {
        match options.len() {
            0 => None,
            n => Some(options[self.0.gen_range(0..n)]),
        }
    }
}

/// Tries every sensible action in the engine and keeps the best position.
///
/// It guesses at random outcomes with dice of its own, so it never sees the
/// cards that will really come.
#[derive(Clone)]
pub struct Greedy(Guess);
impl Greedy {
    pub fn new(seed: u64) -> Self {
        Self(Guess(StdRng::seed_from_u64(seed)))
    }
    pub(super) fn after(&mut self, rules: &Rules, p: &Player, act: Act) -> Option<Player> {
        let mut next = p.clone();
        Engine::new(rules, &mut next, &mut self.0).apply(act).ok()?;
        Some(next)
    }
    fn value(&mut self, rules: &Rules, p: &Player) -> f64 {
        let now = points(rules, p);
        let mut later = p.clone();
        Engine::new(rules, &mut later, &mut self.0).end_turn();
        now + AHEAD * (points(rules, &later) - now)
    }
    /// The best way to play one card from hand, and the position it leads to.
    fn best_play(&mut self, rules: &Rules, p: &Player, uid: i32) -> Option<(Act, Player, f64)> {
        let u = p.hand.iter().find(|u| u.uid == uid && !u.locked)?;
        let d = rules.get(u.id);
        let mut board: Vec<&Unit> = p.board.iter().collect();
        board.sort_by_key(|u| -(u.a + u.h));
        let mut aims: Vec<i32> = board
            .iter()
            .take(2)
            .chain(board.last())
            .map(|u| u.uid)
            .collect();
        aims.dedup();
        aims.push(0);
        let shop = p.shop.iter().filter(|u| rules.get(u.id).minion());
        if !d.minion() {
            aims.extend(shop.max_by_key(|u| u.a + u.h).map(|u| u.uid))
        }
        let mut out: Option<(Act, Player, f64)> = None;
        for aim in aims {
            let act = Act::Play(uid, aim, p.board.len() + 1);
            if let Some(next) = self.after(rules, p, act) {
                let v = self.value(rules, &next);
                if out.as_ref().is_none_or(|o| v > o.2) {
                    out = Some((act, next, v))
                }
            }
        }
        out
    }
    /// Points gained by getting a card and using it right away.
    fn gain(&mut self, rules: &Rules, p: &Player, act: Act, now: f64) -> Option<f64> {
        let mut next = self.after(rules, p, act)?;
        let mut best = self.value(rules, &next);
        let new = next
            .hand
            .iter()
            .find(|u| !p.hand.iter().any(|o| o.uid == u.uid))
            .map(|u| (u.uid, rules.get(u.id).minion()));
        if let Some((uid, minion)) = new {
            if minion
                && next.board.len() >= BOARD
                && let Some(weak) = weakest(rules, &next)
                && let Some(room) = self.after(rules, &next, Act::Sell(weak.0))
            {
                next = room
            }
            if let Some(x) = self.best_play(rules, &next, uid) {
                best = best.max(x.2)
            }
        }
        Some(best - now)
    }
}
impl Brain for Greedy {
    fn act(&mut self, rules: &Rules, me: &Player, partner: &Player) -> Option<Act> {
        if !me.choices.is_empty() {
            let mut best = (f64::MIN, me.choices[0].uid);
            for u in &me.choices {
                let act = Act::Pick(u.uid);
                let v = if me.warp {
                    // A Timewarped spell is worth what playing it does.
                    self.gain(rules, me, act, 0.)
                } else {
                    let next = self.after(rules, me, act);
                    next.map(|next| self.value(rules, &next))
                };
                if let Some(v) = v.filter(|v| *v > best.0) {
                    best = (v, u.uid)
                }
            }
            return Some(Act::Pick(best.1));
        }
        let now = self.value(rules, me);
        if me.turn >= LEVEL_FROM[me.tier.clamp(0, 6) as usize]
            && me.upgrade.is_some_and(|n| n <= me.gold)
        {
            return Some(Act::Level);
        }
        // The partner's third copy is worth more over there.
        for u in &me.hand {
            let d = rules.get(u.id);
            let copies = |p: &Player| p.owned().filter(|x| x.id == u.id && !x.golden).count();
            if d.minion()
                && !u.golden
                && !u.locked
                && copies(partner) == 2
                && copies(me) == 1
                && partner.hand.len() < HAND
                && me.gold > 0
            {
                return Some(Act::Pass(u.uid));
            }
        }
        for u in &me.hand {
            if rules.get(u.id).minion() && me.board.len() >= BOARD {
                continue;
            }
            // A full hand must be emptied even when nothing gains from it.
            let floor = if me.hand.len() >= HAND - 1 {
                f64::MIN
            } else {
                -1.
            };
            if let Some(x) = self.best_play(rules, me, u.uid)
                && x.2 - now > floor
            {
                return Some(x.0);
            }
        }
        if me.board.len() >= BOARD
            && let Some((weak, low)) = weakest(rules, me)
            && me
                .hand
                .iter()
                .any(|u| !u.locked && rules.get(u.id).minion() && worth(rules, me, u) > low + 1.)
        {
            return Some(Act::Sell(weak));
        }
        let mut best = (0.5, None);
        for (v, act) in self.offers(rules, me, now) {
            if v > best.0 {
                best = (v, Some(act))
            }
        }
        if best.1.is_some() {
            return best.1;
        }
        let rolls = me.free > 0 || me.gold > me.refresh_cost;
        // One roll with the last Gold buys nothing, so a good shop waits instead.
        rolls.then_some(Act::Roll)
    }
}
impl Greedy {
    /// Everything that costs Gold and helps right away, with the points gained.
    fn offers(&mut self, rules: &Rules, me: &Player, now: f64) -> Vec<(f64, Act)> {
        let mut out = vec![];
        for u in &me.shop {
            let act = Act::Buy(u.uid);
            out.extend(self.gain(rules, me, act, now).map(|v| (v, act)))
        }
        for u in &me.board {
            let script = &rules.get(u.id).script;
            if script.activation().is_none() || u.used {
                continue;
            }
            for aim in (if script.eats() { &me.shop } else { &me.board })
                .iter()
                .filter(|t| t.uid != u.uid)
                .map(|t| t.uid)
                .chain([0])
            {
                let act = Act::Activate(u.uid, aim);
                out.extend(self.gain(rules, me, act, now).map(|v| (v, act)))
            }
        }
        let powers = power::targets(rules, me).into_iter().map(Act::Power);
        let second = power::second_targets(rules, me).into_iter();
        for act in powers.chain(second.map(Act::Second)) {
            out.extend(self.gain(rules, me, act, now).map(|v| (v, act)))
        }
        out
    }
}

/// How far and how often the planner looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Turns after this one.
    pub ahead: usize,
    /// Futures tried for every action, then again for the better half.
    pub tries: usize,
    /// Purchases compared with levelling, refreshing and waiting.
    pub width: usize,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            ahead: 3,
            tries: 6,
            width: 8,
        }
    }
}
/// Plays every promising action forward and keeps the best one on average.
///
/// The turns ahead are played by `Greedy` against a mirror of its own board.
/// They use dice of their own, so real future cards stay hidden.
pub struct Planner<'a> {
    cat: &'a Catalog,
    plan: Plan,
    greedy: Greedy,
    seed: u64,
    /// Points for an upgrade when a whole Tier behind the usual pace.
    ///
    /// The mirror it fights never upgrades either, so it sees too little in one.
    nudge: f64,
    until: Option<Instant>,
    stop: Option<&'a AtomicBool>,
}
impl<'a> Planner<'a> {
    pub fn new(cat: &'a Catalog, plan: Plan, seed: u64) -> Self {
        Self {
            cat,
            plan,
            greedy: Greedy::new(seed),
            seed,
            nudge: 0.,
            until: None,
            stop: None,
        }
    }
    pub fn nudge(self, nudge: f64) -> Self {
        Self { nudge, ..self }
    }
    /// Settle for the best move so far at this time.
    pub fn until(self, time: Instant) -> Self {
        Self {
            until: Some(time),
            ..self
        }
    }
    /// Nobody waits for the answer anymore once this is set.
    pub fn stop(self, stop: &'a AtomicBool) -> Self {
        Self {
            stop: Some(stop),
            ..self
        }
    }
    fn late(&self) -> bool {
        self.until.is_some_and(|t| Instant::now() >= t)
            || self.stop.is_some_and(|s| s.load(Ordering::Relaxed))
    }
    /// How good the coming fights look after this action.
    fn outlook(&self, rules: &Rules, me: &Player, act: Option<Act>, seed: u64) -> Option<f64> {
        let mut g = Greedy::new(seed);
        let mut p = me.clone();
        if let Some(act) = act {
            p = g.after(rules, &p, act)?
        }
        let nobody = Player::default();
        let mut total = 0.;
        for turn in 0..=self.plan.ahead {
            if turn > 0 || act.is_some() {
                for _ in 0..40 {
                    let Some(next) = g
                        .act(rules, &p, &nobody)
                        .and_then(|a| g.after(rules, &p, a))
                    else {
                        break;
                    };
                    p = next
                }
            }
            p.shut();
            Engine::new(rules, &mut p, &mut g.0).end_turn();
            total += might(rules, &p).ln();
            if turn == self.plan.ahead {
                break;
            }
            let ours = seen(&p, rules, self.cat, None);
            let none = crate::log::Seen::default();
            let end = combat::clash([[&ours, &none], [&ours, &none]], self.cat, &mut g.0.0);
            p.fight = match end.winner {
                Some(0) => Fight::Win,
                Some(_) => Fight::Loss,
                None => Fight::Tie,
            };
            p.gifts.clear();
            let mut e = Engine::new(rules, &mut p, &mut g.0);
            e.bring_home(&end.spoils[0][0]);
            e.begin_turn()
        }
        Some(total)
    }
    /// What every action leads to with the same luck, which makes them comparable.
    fn try_all(&mut self, rules: &Rules, me: &Player, from: &[Option<Act>]) -> Vec<f64> {
        self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let behind = pace::behind(me.turn, me.tier, me.hp + me.armor, self.cat);
        let this = &*self;
        from.par_iter()
            .map(|act| {
                let level = if *act == Some(Act::Level) {
                    this.nudge * behind.min(1.)
                } else {
                    0.
                };
                this.outlook(rules, me, *act, this.seed)
                    .map_or(f64::NEG_INFINITY, |v| v + level)
            })
            .collect()
    }
    fn choose(&mut self, rules: &Rules, me: &Player, mut from: Vec<Option<Act>>) -> Option<Act> {
        let mut sums = vec![0.; from.len()];
        let mut done = 0;
        'think: while from.len() > 1 && done < 4 * self.plan.tries {
            for n in 0..self.plan.tries {
                if done + n > 0 && self.late() {
                    break 'think;
                }
                let seen = self.try_all(rules, me, &from);
                sums.iter_mut().zip(seen).for_each(|(sum, v)| *sum += v)
            }
            done += self.plan.tries;
            let mut order: Vec<usize> = (0..from.len()).collect();
            order.sort_by(|a, b| sums[*b].total_cmp(&sums[*a]));
            order.truncate(from.len().div_ceil(2));
            if order.len() == from.len() {
                order.truncate(1)
            }
            (from, sums) = order.iter().map(|n| (from[*n], sums[*n])).unzip()
        }
        let mut best = 0;
        for n in 1..from.len() {
            if sums[n] > sums[best] {
                best = n
            }
        }
        from[best]
    }
    /// How much stronger the coming boards get with the first action than with
    /// the second: a share, and its standard error. Empty when either is refused.
    pub fn lead(
        &mut self,
        rules: &Rules,
        me: &Player,
        two: [Option<Act>; 2],
        tries: usize,
    ) -> Option<(f64, f64)> {
        let mut gaps = vec![];
        for _ in 0..tries {
            if gaps.len() > 2 && self.late() {
                break;
            }
            let v = self.try_all(rules, me, &two);
            let gap = (v[0] - v[1]) / (self.plan.ahead + 1) as f64;
            if !gap.is_finite() {
                return None;
            }
            gaps.push(gap)
        }
        let n = gaps.len() as f64;
        if n < 2. {
            return None;
        }
        let mean = gaps.iter().sum::<f64>() / n;
        let spread = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / (n - 1.);
        Some((mean, (spread / n).sqrt()))
    }
}
impl Brain for Planner<'_> {
    fn act(&mut self, rules: &Rules, me: &Player, partner: &Player) -> Option<Act> {
        if !me.choices.is_empty() {
            let picks = me.choices.iter().map(|u| Some(Act::Pick(u.uid))).collect();
            return self.choose(rules, me, picks);
        }
        let easy = self.greedy.act(rules, me, partner);
        if let Some(Act::Play(..) | Act::Pass(_)) = easy {
            return easy;
        }
        // Who makes room is worth a closer look.
        if let Some(Act::Sell(_)) = easy {
            let mut row: Vec<(f64, i32)> = (me.board.iter())
                .map(|u| (worth(rules, me, u), u.uid))
                .collect();
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut from: Vec<_> = row.iter().take(3).map(|x| Some(Act::Sell(x.1))).collect();
            from.push(None);
            let act = self.choose(rules, me, from);
            if act.is_some() {
                return act;
            }
        }
        let now = self.greedy.value(rules, me);
        let mut offers = self.greedy.offers(rules, me, now);
        offers.sort_by(|a, b| b.0.total_cmp(&a.0));
        offers.truncate(self.plan.width);
        let mut from: Vec<Option<Act>> = offers.iter().map(|x| Some(x.1)).collect();
        if me.upgrade.is_some_and(|n| n <= me.gold) {
            from.push(Some(Act::Level))
        }
        if me.free > 0 || me.gold >= me.refresh_cost {
            from.push(Some(Act::Roll))
        }
        from.push(None);
        self.choose(rules, me, from)
    }
}
/// Rough fighting strength of a board, never below one.
pub(super) fn might(rules: &Rules, p: &Player) -> f64 {
    let sum: f64 = p.board.iter().map(|u| worth(rules, p, u)).sum();
    sum.max(1.)
}

/// The minion a full board can spare most easily.
fn weakest(rules: &Rules, p: &Player) -> Option<(i32, f64)> {
    p.board
        .iter()
        .map(|u| (u.uid, worth(rules, p, u)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}
/// A rough value of one minion on this board.
pub(super) fn worth(rules: &Rules, p: &Player, u: &Unit) -> f64 {
    let d = rules.get(u.id);
    let has = |k: u16| f64::from(u.kw & k != 0);
    let (a, h, tier) = (f64::from(u.a), f64::from(u.h), f64::from(d.tier));
    let friends = p
        .board
        .iter()
        .filter(|o| o.uid != u.uid && rules.get(o.id).tribes & d.tribes != 0)
        .count();
    let copies = p.owned().filter(|o| o.id == u.id && !o.golden).count();
    let triple = if u.golden || copies < 2 {
        0.
    } else {
        3. + tier
    };
    a + h
        + has(SHIELD) * a
        + has(REBORN) * (1. + a / 2.)
        + has(WINDFURY) * a / 2.
        + has(VENOMOUS) * (6. + 3. * tier)
        + has(DEATHRATTLE) * tier
        + ENGINE * lasting(d) * tier
        + 2. * tier
        + friends as f64
        + triple
}
/// Effects a minion keeps giving while it stays on the board.
fn lasting(d: &CardDef) -> f64 {
    let s = &d.script;
    let often = |w: &When| {
        !matches!(
            w,
            When::Play | When::Sold | When::Discarded | When::PlayedInHand(_)
        )
    };
    let p = &s.passive;
    let doubles = p.battlecries.max(p.turn_ends).max(p.spells).max(0);
    let other = p.spell_power != (0, 0) || p.extra_spells > 0 || p.free_passes > 0;
    let mut n = s.on.iter().filter(|x| often(&x.0)).count() + s.fight.len();
    n += doubles as usize + usize::from(other);
    n as f64
}
/// A rough value of a whole position between actions.
pub(super) fn points(rules: &Rules, p: &Player) -> f64 {
    let sum = |v: (i32, i32)| f64::from(v.0 + v.1);
    let board: f64 = p.board.iter().map(|u| worth(rules, p, u)).sum();
    let hand: f64 = p
        .hand
        .iter()
        .map(|u| {
            if rules.get(u.id).minion() {
                0.6 * worth(rules, p, u)
            } else {
                // Holding a spell is worth less than nearly any use of it.
                0.5
            }
        })
        .sum();
    let lasting = sum(p.spell_power)
        + sum(p.gems)
        + sum(p.tavern_all)
        + sum(p.deity)
        + p.gusts.iter().map(|v| sum(*v)).sum::<f64>() / 4.
        + p.auras.iter().map(|v| sum(*v)).sum::<f64>()
        + p.tavern
            .iter()
            .filter(|t| !t.3)
            .map(|t| sum((t.1, t.2)))
            .sum::<f64>();
    board
        + hand
        + 2. * lasting
        + GOLD * f64::from(p.wallet())
        + 2. * f64::from(p.gold_next + 3 * p.gold_max)
        + f64::from(p.free)
        + if p.choices.is_empty() { 0. } else { 8. }
        + if p.second.is_some() { 14. } else { 0. }
        + 0.5 * f64::from(p.hp + p.armor)
}
