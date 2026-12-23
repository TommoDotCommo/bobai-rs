//! Replays recorded turns through the engine and compares every result.
//!
//! Random outcomes are searched for: a step passes when some legal outcome
//! reproduces the next recorded position exactly.
use super::{engine::*, rules::Rules, script::*, state::*};
use crate::{
    coach::{Step, Tape},
    model::Catalog,
};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::collections::BTreeMap;

/// Upper bound on the outcomes tried for one action.
const TRIES: usize = 4000;

/// Follows one path through the open outcomes of an action.
struct Script<'a> {
    path: Vec<(usize, usize)>,
    at: usize,
    /// Cards that appeared in the recording, by place.
    seen: &'a [(Place, Id)],
    used: Vec<bool>,
    /// A random card that the recording does not contain.
    missing: bool,
    /// Rolls outcomes instead of following the path.
    dice: Option<StdRng>,
}
impl Script<'_> {
    fn branch(&mut self, n: usize) -> usize {
        if n < 2 {
            return 0;
        }
        if let Some(dice) = &mut self.dice {
            return dice.gen_range(0..n);
        }
        if self.at == self.path.len() {
            self.path.push((0, n))
        }
        self.at += 1;
        self.path[self.at - 1].0
    }
}
impl Chance for Script<'_> {
    fn pick(&mut self, n: usize) -> usize {
        self.branch(n)
    }
    fn card(&mut self, options: &[Id], place: Place) -> Option<Id> {
        let mut fit: Vec<usize> = vec![];
        for (n, (p, id)) in self.seen.iter().enumerate() {
            if *p == place
                && !self.used[n]
                && options.contains(id)
                && !fit.iter().any(|m| self.seen[*m].1 == *id)
            {
                fit.push(n)
            }
        }
        if fit.is_empty() {
            self.missing = true;
            return None;
        }
        // Shops and offers are sets, so their order does not matter.
        let n = if matches!(place, Place::Shop | Place::Choices) {
            fit[0]
        } else {
            fit[self.branch(fit.len())]
        };
        self.used[n] = true;
        Some(self.seen[n].1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// The engine reproduced the recorded position.
    Match,
    /// The action involved card text the engine does not model.
    Gap(Vec<String>),
    /// Everything matches except cards that arrived from the partner.
    Partner(usize),
    /// The engine claimed to know the rules and got a different position.
    Differs(Vec<String>),
    /// Not a decision the engine can replay.
    Skipped(&'static str),
}
#[derive(Clone, Debug)]
pub struct Checked {
    pub game: usize,
    pub step: usize,
    pub turn: i32,
    pub action: String,
    pub card: String,
    pub verdict: Verdict,
}
#[derive(Default)]
pub struct Report {
    pub steps: Vec<Checked>,
    /// Pool cards with every sentence compiled, and all pool cards.
    pub cards: (usize, usize),
    pub gaps: BTreeMap<String, usize>,
    pub turns: Vec<TurnCheck>,
}
impl Report {
    pub fn count(&self, action: Option<&str>) -> [usize; 5] {
        let mut n = [0; 5];
        for s in self
            .steps
            .iter()
            .filter(|s| action.is_none_or(|a| a == s.action))
        {
            n[match s.verdict {
                Verdict::Match => 0,
                Verdict::Partner(_) => 1,
                Verdict::Gap(_) => 2,
                Verdict::Differs(_) => 3,
                Verdict::Skipped(_) => 4,
            }] += 1
        }
        n
    }
    pub fn summary(&self) -> String {
        let [ok, gift, gap, bad, skip] = self.count(None);
        let total = (ok + gift + gap + bad).max(1);
        format!(
            "{ok}/{total} recorded actions reproduced ({:.1}%) · {gift} match except for a card from the partner · {gap} need missing card rules · {bad} differ · {skip} skipped\n{}/{} pool cards compiled for the recruit phase",
            100. * ok as f64 / total as f64,
            self.cards.0,
            self.cards.1
        )
    }
}

type Row = (Id, i32, i32, u16, bool);
fn row(u: &Unit) -> Row {
    (u.id, u.a, u.h, u.kw & BONUS, u.golden)
}
fn show(rules: &Rules, r: &Row) -> String {
    let mut s = format!("{} {}/{}", rules.get(r.0).name, r.1, r.2);
    for (bit, c) in [
        (TAUNT, 'T'),
        (SHIELD, 'S'),
        (REBORN, 'R'),
        (WINDFURY, 'W'),
        (VENOMOUS, 'V'),
    ] {
        if r.3 & bit != 0 {
            s.push(c)
        }
    }
    if r.4 {
        s.push('★')
    }
    s
}
/// Differences between the engine's position and the recorded one.
pub fn compare(rules: &Rules, got: &Player, want: &Player) -> Vec<String> {
    let mut out = vec![];
    let mut num = |name: &str, a: i32, b: i32| {
        if a != b {
            out.push(format!("{name} {a}, recorded {b}"))
        }
    };
    num("Gold", got.gold, want.gold);
    num("Tier", got.tier, want.tier);
    num(
        "Upgrade",
        got.upgrade.unwrap_or(-1),
        want.upgrade.unwrap_or(-1),
    );
    num("Free refreshes", got.free, want.free);
    num("Health", got.hp + got.armor, want.hp + want.armor);
    num("Gem attack", got.gems.0, want.gems.0);
    num("Gem health", got.gems.1, want.gems.1);
    let mut rows = |name: &str, a: &[Unit], b: &[Unit], sorted: bool| {
        let mut x: Vec<Row> = a.iter().map(row).collect();
        let mut y: Vec<Row> = b.iter().map(row).collect();
        if sorted {
            x.sort();
            y.sort()
        }
        if x == y {
            return;
        }
        let list = |x: &[Row], y: &[Row]| {
            let mut y = y.to_vec();
            x.iter()
                .filter(|v| match y.iter().position(|w| w == *v) {
                    Some(n) => {
                        y.remove(n);
                        false
                    }
                    None => true,
                })
                .map(|v| show(rules, v))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (more, less) = (list(&x, &y), list(&y, &x));
        out.push(if more.is_empty() && less.is_empty() {
            format!("{name} order")
        } else {
            format!("{name} [{more}], recorded [{less}]")
        })
    };
    rows("Board", &got.board, &want.board, false);
    rows("Hand", &got.hand, &want.hand, true);
    rows("Choices", &got.choices, &want.choices, true);
    if want.choices.is_empty() {
        rows("Shop", &got.shop, &want.shop, true);
        // Prices of the cards that stayed in the shop.
        for u in &got.shop {
            if let Some(w) = want.shop.iter().find(|w| w.uid == u.uid)
                && w.cost != u.cost
            {
                out.push(format!(
                    "{} costs {}, recorded {}",
                    rules.get(u.id).name,
                    u.cost,
                    w.cost
                ))
            }
        }
    }
    out
}
fn action(s: &Step) -> Option<Act> {
    let at = s.position.max(0) as usize;
    Some(match s.action.as_str() {
        "BUY" => Act::Buy(s.played),
        "PLAY" => Act::Play(s.played, s.target, at),
        "SELL" => Act::Sell(s.played),
        "ROLL" => Act::Roll,
        "LEVEL" => Act::Level,
        "FREEZE" => Act::Freeze,
        "POWER" => Act::Power(s.target),
        "BOARD" if at > 0 && s.target <= 0 => Act::Move(s.played, at),
        "BOARD" => Act::Activate(s.played, s.target),
        "PASS" => Act::Pass(s.played),
        "PICK" => Act::Pick(s.played),
        _ => return None,
    })
}
/// Cards in the recorded result that were not there before.
fn arrivals(before: &Player, after: &Player) -> Vec<(Place, Id)> {
    let known: Vec<i32> = before
        .owned()
        .chain(&before.shop)
        .chain(&before.choices)
        .map(|u| u.uid)
        .collect();
    let mut out = vec![];
    for (place, row) in [
        (Place::Shop, &after.shop),
        (Place::Choices, &after.choices),
        (Place::Hand, &after.hand),
        (Place::Board, &after.board),
    ] {
        out.extend(
            row.iter()
                .filter(|u| !known.contains(&u.uid))
                .map(|u| (place, u.id)),
        )
    }
    // Transformed minions keep their identity in the log.
    for u in after.board.iter().chain(&after.shop) {
        if before
            .board
            .iter()
            .chain(&before.shop)
            .any(|b| b.uid == u.uid && b.id != u.id)
        {
            out.push((Place::Board, u.id))
        }
    }
    // A card can arrive in hand and be offered again in the same step.
    let boards: Vec<_> = out
        .iter()
        .filter(|x| x.0 == Place::Board)
        .map(|x| (Place::Hand, x.1))
        .collect();
    out.extend(boards);
    out
}
/// Runs one action and returns the closest result with its verdict.
pub fn check(rules: &Rules, before: &Player, act: Act, after: &Player) -> (Verdict, Player) {
    let first = search(rules, before, act, after, &[]);
    if matches!(first.0, Verdict::Match) {
        return first;
    }
    // In Duos the partner can hand over a card at any moment.
    let gifts: Vec<Unit> = after
        .hand
        .iter()
        .filter(|u| {
            !before
                .owned()
                .chain(&before.shop)
                .chain(&before.choices)
                .any(|x| x.uid == u.uid)
        })
        .cloned()
        .collect();
    let mut gifts = gifts;
    // A gift can complete a triple, which leaves only the golden card visible.
    for g in after.hand.iter().filter(|u| u.golden) {
        let d = rules.get(g.id);
        let Some(id) = d.twin.filter(|_| d.golden) else {
            continue;
        };
        let b = rules.get(id);
        let aura = first.1.aura(b.tribes);
        let mine: Vec<&Unit> = first.1.owned().filter(|u| u.id == id).collect();
        if mine.len() == 2 && !before.owned().any(|u| u.uid == g.uid) {
            let spent = |f: fn(&Unit) -> i32, base: i32, aura: i32| {
                mine.iter().map(|u| f(u) - base - aura).sum::<i32>()
            };
            gifts.push(Unit {
                id,
                uid: g.uid,
                a: b.a + g.a - d.a - spent(|u| u.a, b.a, aura.0),
                h: b.h + g.h - d.h - spent(|u| u.h, b.h, aura.1),
                kw: b.kw,
                ..Default::default()
            })
        }
    }
    for n in 1..=gifts.len().min(3) {
        for from in 0..=gifts.len() - n {
            let (v, p) = search(rules, before, act, after, &gifts[from..from + n]);
            if matches!(v, Verdict::Match) {
                return (Verdict::Partner(n), p);
            }
        }
    }
    first
}
fn search(
    rules: &Rules,
    before: &Player,
    act: Act,
    after: &Player,
    gifts: &[Unit],
) -> (Verdict, Player) {
    let seen = arrivals(before, after);
    let mut path = vec![];
    let mut best: Option<(Vec<String>, Vec<String>, Player)> = None;
    for _ in 0..TRIES {
        let mut chance = Script {
            path: std::mem::take(&mut path),
            at: 0,
            used: vec![false; seen.len()],
            seen: &seen,
            missing: false,
            dice: None,
        };
        let mut p = before.clone();
        let mut e = Engine::new(rules, &mut p, &mut chance);
        let done = e.apply(act);
        for g in gifts {
            e.receive(g.clone())
        }
        let mut gaps = std::mem::take(&mut e.gaps);
        gaps.sort();
        gaps.dedup();
        let mut diff = compare(rules, &p, after);
        if let Err(why) = done {
            diff.insert(0, format!("Refused: {why}"))
        }
        if chance.missing && !diff.is_empty() {
            diff.push("A random card came from outside the modeled options".into())
        }
        let better = best.as_ref().is_none_or(|b| diff.len() < b.0.len());
        let done = diff.is_empty();
        if better {
            best = Some((diff, gaps, p))
        }
        if done {
            break;
        }
        // Advance to the next combination of outcomes.
        path = std::mem::take(&mut chance.path);
        while path.last().is_some_and(|x| x.0 + 1 >= x.1) {
            path.pop();
        }
        match path.last_mut() {
            Some(x) => x.0 += 1,
            None => break,
        }
    }
    let (diff, mut gaps, p) = best.unwrap();
    if !diff.is_empty() {
        // A minion with unknown text on the board may have reacted.
        for u in before.board.iter().chain(&p.board) {
            let d = rules.get(u.id);
            gaps.extend(d.script.gaps.iter().map(|g| format!("{}: {g}", d.name)))
        }
        gaps.sort();
        gaps.dedup()
    }
    let verdict = if !gaps.is_empty() {
        Verdict::Gap(gaps)
    } else if diff.is_empty() {
        Verdict::Match
    } else {
        Verdict::Differs(diff)
    };
    (verdict, p)
}
/// What the engine got right between the last action of a turn and the next one.
#[derive(Clone, Debug, Default)]
pub struct TurnCheck {
    pub turn: i32,
    pub gold: Option<(i32, i32)>,
    pub upgrade: Option<(i32, i32)>,
    pub shop_size: Option<(usize, usize)>,
    /// Minions whose stats and keywords were predicted, and all minions.
    pub minions: (usize, usize),
    pub notes: Vec<String>,
    /// The same minions after the recorded fight was simulated many times.
    pub fought: Vec<Fought>,
}
/// Attack plus Health of one minion as the next turn begins.
#[derive(Clone, Debug, Default)]
pub struct Fought {
    pub name: String,
    /// As it went into the fight.
    pub before: i32,
    pub mean: f64,
    /// The least and the most that any simulated fight led to.
    pub range: (i32, i32),
    pub recorded: i32,
}
/// How often a recorded fight is simulated.
const FIGHTS: u64 = 200;
/// Sends a player into the fight that was recorded for this turn, the way
/// `lobby` does, and compares what each minion brings home. `roll` plays the
/// last action and the end of the turn with other luck than `ready` had.
fn fought(
    rules: &Rules,
    cat: &Catalog,
    ready: &Player,
    roll: impl Fn(StdRng) -> Player,
    tape: &Tape,
    next: &Player,
) -> Vec<Fought> {
    let turn = ready.turn;
    let (Some(boards), Some(wave)) = (
        tape.teams.get(&turn),
        tape.waves.iter().find(|w| w.left.turn == turn),
    ) else {
        return vec![];
    };
    // The team's boards are listed in fighting order.
    let me = usize::from(!wave.ours);
    let deity = boards[me].deity.as_ref().map(|d| d.dbid);
    let mut ours = [&boards[0], &boards[1]].map(Clone::clone);
    let mut ends = vec![];
    for seed in 0..FIGHTS {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut p = roll(StdRng::seed_from_u64(seed));
        ours[me] = super::lobby::seen(&p, rules, cat, deity);
        let end = crate::combat::clash(
            [[&ours[0], &ours[1]], [&boards[2], &boards[3]]],
            cat,
            &mut rng,
        );
        let result = match end.winner {
            None => Fight::Tie,
            Some(0) => Fight::Win,
            _ => Fight::Loss,
        };
        p.fight = result;
        let mut dice = super::play::Dice::new(seed);
        let mut e = Engine::new(rules, &mut p, &mut dice);
        e.bring_home(&end.spoils[0][me]);
        e.begin_turn();
        ends.push((result == ready.fight, p.board))
    }
    // Fights that ended like the recorded one say more, if there are enough.
    if ends.iter().filter(|e| e.0).count() >= 20 {
        ends.retain(|e| e.0)
    }
    let sum = |u: &Unit| u.a + u.h;
    let row = ready.board.iter().zip(&next.board).enumerate();
    row.filter(|(_, (a, b))| a.id == b.id)
        .filter_map(|(n, (a, b))| {
            let all = ends.iter().filter_map(|e| e.1.get(n));
            let all: Vec<i32> = all.filter(|u| u.id == a.id).map(sum).collect();
            Some(Fought {
                name: rules.get(a.id).name.clone(),
                before: sum(a),
                mean: all.iter().map(|x| f64::from(*x)).sum::<f64>() / all.len() as f64,
                range: (*all.iter().min()?, *all.iter().max()?),
                recorded: sum(b),
            })
        })
        .collect()
}
fn turn(
    rules: &Rules,
    before: &Player,
    act: Act,
    next: &crate::model::State,
    cat: &Catalog,
    tape: &Tape,
) -> (TurnCheck, Player) {
    let (raw, _) = observe(next, rules, None);
    let mut seen = arrivals(before, &raw);
    seen.sort_by_key(|x| x.0 != Place::Shop);
    let mut path = vec![];
    let mut best: Option<(usize, Player, Player)> = None;
    for _ in 0..500 {
        let mut chance = Script {
            path: std::mem::take(&mut path),
            at: 0,
            used: vec![false; seen.len()],
            seen: &seen,
            missing: false,
            dice: None,
        };
        let mut p = before.clone();
        let _ = Engine::new(rules, &mut p, &mut chance).apply(act);
        // Nobody recorded the cards that a last refresh found.
        for (used, x) in chance.used.iter_mut().zip(&seen) {
            *used &= x.0 != Place::Shop
        }
        Engine::new(rules, &mut p, &mut chance).end_turn();
        let ready = p.clone();
        Engine::new(rules, &mut p, &mut chance).begin_turn();
        let right = p
            .board
            .iter()
            .zip(&raw.board)
            .filter(|(x, y)| row(x) == row(y))
            .count();
        if best.as_ref().is_none_or(|b| right > b.0) {
            best = Some((right, p, ready))
        }
        path = std::mem::take(&mut chance.path);
        while path.last().is_some_and(|x| x.0 + 1 >= x.1) {
            path.pop();
        }
        match path.last_mut() {
            Some(x) => x.0 += 1,
            None => break,
        }
    }
    let (right, p, ready) = best.unwrap();
    let roll = |dice| {
        let mut chance = Script {
            path: vec![],
            at: 0,
            used: vec![false; seen.len()],
            seen: &seen,
            missing: false,
            dice: Some(dice),
        };
        let mut p = before.clone();
        let mut e = Engine::new(rules, &mut p, &mut chance);
        let _ = e.apply(act);
        e.end_turn();
        p
    };
    let notes = p
        .board
        .iter()
        .zip(&raw.board)
        .filter(|(x, y)| row(x) != row(y))
        .map(|(x, y)| {
            format!(
                "{}, recorded {}",
                show(rules, &row(x)),
                show(rules, &row(y))
            )
        })
        .collect();
    let check = TurnCheck {
        turn: next.turn,
        gold: Some((p.gold, raw.gold)),
        upgrade: Some((p.upgrade.unwrap_or(-1), raw.upgrade.unwrap_or(-1))),
        shop_size: Some((p.shop.len(), raw.shop.len())),
        minions: (right, raw.board.len()),
        notes,
        fought: fought(rules, cat, &ready, roll, tape, &raw),
    };
    (check, p)
}
fn game(
    rules: &Rules,
    cat: &Catalog,
    index: usize,
    tape: &Tape,
    out: &mut Vec<Checked>,
    turns: &mut Vec<TurnCheck>,
) {
    let mut hidden: Option<Player> = None;
    for (n, pair) in tape.steps.windows(2).enumerate() {
        let [a, b] = pair else { continue };
        let card = a
            .state
            .get(a.played)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let mut push = |verdict| {
            out.push(Checked {
                game: index,
                step: n,
                turn: a.state.turn,
                action: a.action.clone(),
                card: card.clone(),
                verdict,
            })
        };
        let (before, unknown) = observe(&a.state, rules, hidden.as_ref());
        let next_turn = a.state.turn != b.state.turn;
        // The recorder logs a shop card that was picked up and dropped as a buy.
        if a.action == "BUY" && a.position > 0 {
            push(Verdict::Skipped("Shop card moved, not bought"));
            hidden = Some(before);
            continue;
        }
        let Some(act) = action(a).filter(|_| a.state.turn > 0) else {
            push(Verdict::Skipped("Unrecognized action"));
            hidden = Some(before);
            continue;
        };
        if next_turn {
            // The fight sits between these two positions.
            push(Verdict::Skipped("Last action of the turn"));
            let mut before = before;
            before.fight = match tape.fights.get(&a.state.turn).map(String::as_str) {
                Some("Win") => Fight::Win,
                Some("Loss") => Fight::Loss,
                Some("Tie") => Fight::Tie,
                _ => Fight::Unknown,
            };
            let (seen, p) = turn(rules, &before, act, &b.state, cat, tape);
            if unknown.is_empty() && b.state.turn == a.state.turn + 1 && b.state.phase == "recruit"
            {
                turns.push(seen)
            }
            hidden = Some(p);
            continue;
        }
        if !unknown.is_empty() {
            push(Verdict::Skipped("Unknown card"));
            hidden = Some(before);
            continue;
        }
        let (mut after, _) = observe(&b.state, rules, Some(&before));
        // The first choice of a game can come before any shop was recorded.
        if !before.choices.is_empty() && before.shop.is_empty() && !before.warp {
            after.shop.clear()
        }
        let (verdict, p) = check(rules, &before, act, &after);
        // An action the game did not carry out leaves the hidden state alone.
        let refused = matches!(verdict, Verdict::Differs(_)) && p.gold != after.gold;
        push(verdict);
        hidden = Some(if refused { before } else { p })
    }
}
pub fn run(cat: &Catalog, tapes: &[(String, Tape)]) -> Report {
    let rules = Rules::new(cat);
    let mut r = Report::default();
    for c in rules.cards.iter().filter(|c| c.pool) {
        r.cards.1 += 1;
        r.cards.0 += usize::from(c.script.gaps.is_empty())
    }
    for (n, (_, tape)) in tapes.iter().enumerate() {
        game(&rules, cat, n, tape, &mut r.steps, &mut r.turns)
    }
    for s in &r.steps {
        if let Verdict::Gap(g) = &s.verdict {
            for x in g {
                *r.gaps.entry(x.clone()).or_default() += 1
            }
        }
    }
    r
}
