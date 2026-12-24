//! Lessons drawn from saved games. Every comparison here is an association in a
//! small personal sample. Nothing in this module changes planner scoring.
use crate::{
    coach::{Step, Tape},
    model::*,
    planner::Action,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const REPORT: &str = "insights.json";
/// Turns needed on both sides before a comparison can name a winner.
const MIN_TURNS: usize = 8;

pub fn mode(t: &Tape) -> &str {
    t.steps
        .iter()
        .map(|x| x.state.mode.as_str())
        .find(|m| matches!(*m, "solo" | "duos"))
        .unwrap_or("")
}
fn verb(kind: &str) -> &'static str {
    match kind {
        "BUY" => "buy",
        "PLAY" => "play",
        "SELL" => "sell",
        "ROLL" => "refresh",
        "LEVEL" => "level",
        "FREEZE" => "freeze",
        "PASS" => "pass",
        "PICK" => "pick",
        "POWER" => "hero power",
        "END_TURN" => "end turn",
        "ACTIVATE" => "activate",
        _ => "other",
    }
}
fn same_card(s: &State, a: i32, b: i32) -> bool {
    a == b
        || s.get(a)
            .zip(s.get(b))
            .is_some_and(|(x, y)| x.name == y.name)
}

impl Tape {
    /// True when the advised move still happened later on the same turn.
    fn done_later(&self, index: usize, kind: &str, id: i32) -> bool {
        let s = &self.steps[index].state;
        self.steps[index + 1..]
            .iter()
            .take_while(|x| x.state.turn == s.turn)
            .any(|x| {
                x.action == kind
                    && (id == 0
                        || x.played == id
                        || s.get(id)
                            .zip(x.state.get(x.played))
                            .is_some_and(|(a, b)| a.name == b.name))
            })
    }
    /// Decisions that went another way for good, not merely in another order.
    pub fn disagreements(&self) -> Vec<usize> {
        (0..self.steps.len())
            .filter(|&i| {
                let x = &self.steps[i];
                x.agrees() == Some(false) && !self.done_later(i, &x.kind, x.recommended)
            })
            .collect()
    }
    /// The first decision of the next turn, or of this turn and then the one before.
    pub fn turn_from(&self, now: usize, forward: bool) -> usize {
        let Some(turn) = self.steps.get(now).map(|s| s.state.turn) else {
            return 0;
        };
        let first = |turn| self.steps.iter().position(|s| s.state.turn == turn);
        if forward {
            return self.steps[now..]
                .iter()
                .position(|s| s.state.turn > turn)
                .map_or(now, |i| now + i);
        }
        let start = first(turn).unwrap_or(now);
        if start < now || start == 0 {
            return start;
        }
        first(self.steps[start - 1].state.turn).unwrap_or(0)
    }
}

/// The next listed decision after `now`, wrapping to the start.
pub fn next_after(list: &[usize], now: usize) -> Option<usize> {
    list.iter()
        .find(|i| **i > now)
        .or_else(|| list.first())
        .copied()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Example {
    pub game: String,
    pub step: usize,
    pub turn: i32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub advised: String,
    pub did: String,
    /// Turns with a decided fight, not individual clicks.
    pub turns: usize,
    pub wins: usize,
    /// Win rate gap in percentage points against similar turns without it.
    pub gap: Option<f64>,
    pub margin: f64,
    pub verdict: String,
    pub examples: Vec<Example>,
}
impl Group {
    pub fn title(&self) -> String {
        if self.advised == self.did {
            format!("Another {} than advised", self.did)
        } else {
            format!("Advised {} · you chose {}", self.advised, self.did)
        }
    }
    pub fn detail(&self) -> String {
        let mut s = format!("Won {} of {} fights", self.wins, self.turns);
        if let Some(gap) = self.gap {
            s += &format!(
                " · {gap:+.0} points vs similar turns (± {:.0})",
                self.margin
            );
        }
        s
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub version: String,
    pub games: usize,
    pub decisions: usize,
    pub agreed: usize,
    pub order_only: usize,
    pub groups: Vec<Group>,
}
impl Report {
    pub fn summary(&self) -> String {
        format!(
            "{} games · {} comparable decisions · {} matched · {} in another order · {} different",
            self.games,
            self.decisions,
            self.agreed,
            self.order_only,
            self.decisions - self.agreed - self.order_only
        )
    }
    pub fn load(root: &Path) -> Option<Self> {
        let mut report: Self = serde_json::from_slice(&fs::read(root.join(REPORT)).ok()?).ok()?;
        // Reports from before v0.49 were written under the old name.
        for g in &mut report.groups {
            if let Some(rest) = g.verdict.strip_prefix("BobAI") {
                g.verdict = format!("MechaBob{rest}");
            }
        }
        Some(report)
    }
}

fn phase(turn: i32) -> usize {
    match turn {
        ..=4 => 0,
        5..=8 => 1,
        _ => 2,
    }
}

/// Mantel-Haenszel style risk difference across game phases, in points. The wide
/// 2.8 sigma margin allows for testing a dozen or more habits at once.
fn compare(with: [[usize; 2]; 3], without: [[usize; 2]; 3]) -> Option<(f64, f64)> {
    let (mut top, mut weight, mut variance) = (0., 0., 0.);
    let (mut a, mut b) = (0, 0);
    for (x, y) in with.iter().zip(&without) {
        let (nx, ny) = (x[1] as f64, y[1] as f64);
        if x[1] == 0 || y[1] == 0 {
            continue;
        }
        a += x[1];
        b += y[1];
        let w = nx * ny / (nx + ny);
        top += w * (x[0] as f64 / nx - y[0] as f64 / ny);
        weight += w;
        // Smoothed rates keep tiny all-win groups from looking certain.
        let p = (x[0] as f64 + 1.) / (nx + 2.);
        let q = (y[0] as f64 + 1.) / (ny + 2.);
        variance += w * w * (p * (1. - p) / nx + q * (1. - q) / ny);
    }
    (a >= MIN_TURNS && b >= MIN_TURNS)
        .then(|| (100. * top / weight, 280. * variance.sqrt() / weight))
}

/// Compare saved choices with what the current planner says about them.
pub fn analyze(records: &[(String, Tape)], advise: impl Fn(&Step) -> Vec<Action>) -> Report {
    #[derive(Default)]
    struct Bucket {
        turns: BTreeSet<(usize, i32)>,
        examples: Vec<Example>,
    }
    let mut out = Report {
        version: env!("CARGO_PKG_VERSION").into(),
        games: records.len(),
        ..Default::default()
    };
    let mut buckets = BTreeMap::<(&str, &str), Bucket>::new();
    for (game, (name, tape)) in records.iter().enumerate() {
        for (i, step) in tape.steps.iter().enumerate() {
            if matches!(step.action.as_str(), "UNKNOWN" | "BOARD" | "") || step.state.turn < 1 {
                continue;
            }
            let plan = advise(step);
            let Some(first) = plan.first() else { continue };
            out.decisions += 1;
            let id = first.target_entity_id;
            // Both cards in a Timewarped basket are the same recommendation.
            let matches = |a: &Action| {
                a.kind == step.action
                    && (a.target_entity_id == 0
                        || matches!(a.kind, "FREEZE" | "ROLL" | "LEVEL")
                        || same_card(&step.state, a.target_entity_id, step.played))
            };
            if matches(first) || step.state.alternate && plan.iter().any(matches) {
                out.agreed += 1;
                continue;
            }
            // Order also covers playing a later step of the advised line now.
            if plan.iter().skip(1).any(matches)
                && !matches!(step.action.as_str(), "ROLL" | "LEVEL" | "FREEZE")
                || tape.done_later(i, first.kind, id)
            {
                out.order_only += 1;
                continue;
            }
            let bucket = buckets
                .entry((verb(first.kind), verb(&step.action)))
                .or_default();
            bucket.turns.insert((game, step.state.turn));
            if bucket
                .examples
                .iter()
                .all(|e| e.game != *name || e.turn != step.state.turn)
            {
                bucket.examples.push(Example {
                    game: name.clone(),
                    step: i,
                    turn: step.state.turn,
                });
            }
        }
    }
    let mut fights = vec![];
    for (game, (_, tape)) in records.iter().enumerate() {
        for (&turn, result) in &tape.fights {
            if let Some(won) = match result.as_str() {
                "Win" => Some(true),
                "Loss" => Some(false),
                _ => None,
            } {
                fights.push((game, turn, won));
            }
        }
    }
    for ((advised, did), mut b) in buckets {
        let (mut with, mut without) = ([[0; 2]; 3], [[0; 2]; 3]);
        for &(game, turn, won) in &fights {
            let side = if b.turns.contains(&(game, turn)) {
                &mut with
            } else {
                &mut without
            };
            side[phase(turn)][0] += usize::from(won);
            side[phase(turn)][1] += 1;
        }
        let result = compare(with, without);
        let verdict = match result {
            None => "Too few fights to compare",
            Some((gap, margin)) if gap > margin => "Your choice came out ahead",
            Some((gap, margin)) if -gap > margin => "MechaBob's advice came out ahead",
            Some(_) => "No clear winner",
        };
        // Lost fights make the most useful examples.
        b.examples.sort_by_key(|e| {
            records
                .iter()
                .find(|(n, _)| *n == e.game)
                .and_then(|(_, t)| t.fights.get(&e.turn))
                .is_none_or(|r| r != "Loss")
        });
        b.examples.truncate(4);
        out.groups.push(Group {
            advised: advised.into(),
            did: did.into(),
            turns: with.iter().map(|x| x[1]).sum(),
            wins: with.iter().map(|x| x[0]).sum(),
            gap: result.map(|r| r.0),
            margin: result.map_or(0., |r| r.1),
            verdict: verdict.into(),
            examples: b.examples,
        });
    }
    out.groups
        .sort_by_key(|g| std::cmp::Reverse((g.gap.is_some(), g.turns)));
    out
}

pub fn run(root: &Path, cat: &Catalog) -> Result<Report> {
    let records = crate::history::History::open(root)?.recordings()?;
    let report = analyze(&records, |s| s.reconsider(cat));
    let temp = root.join(format!("{REPORT}.{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec(&report)?)?;
    fs::rename(temp, root.join(REPORT))?;
    Ok(report)
}

/// One simulated fight from a recording, with what actually happened.
#[derive(Clone, Debug, Serialize)]
pub struct Fight {
    pub turn: i32,
    pub odds: Option<[i32; 3]>,
    pub result: String,
}
/// Fight-by-fight odds from the recorded opening boards.
pub fn odds_curve(tape: &Tape, cat: &Catalog) -> Vec<Fight> {
    let duos = mode(tape) == "duos";
    tape.fights
        .iter()
        .map(|(&turn, result)| {
            let odds = if duos {
                tape.teams
                    .get(&turn)
                    .filter(|b| b.iter().all(|v| v.turn == turn))
                    .and_then(|b| crate::combat::duos(b.each_ref(), cat, true))
            } else {
                tape.waves
                    .iter()
                    .find(|w| w.ours && w.left.turn == turn)
                    .and_then(|w| crate::combat::captured_odds(w, cat, 400))
            };
            Fight {
                turn,
                odds,
                result: result.clone(),
            }
        })
        .collect()
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Luck {
    pub fights: usize,
    pub wins: usize,
    pub expected: f64,
}
impl Luck {
    pub fn summary(&self) -> String {
        let gap = self.wins as f64 - self.expected;
        let read = if self.fights < 5 || gap.abs() < 1. {
            "results matched the boards"
        } else if gap > 0. {
            "you ran above the odds"
        } else {
            "you ran below the odds"
        };
        format!(
            "Won {} · expected {:.1} across {} simulated fights · {read}",
            self.wins, self.expected, self.fights
        )
    }
}
/// Compare decided fights with their simulated win chance. Ties are left out.
pub fn luck(curve: &[Fight]) -> Option<Luck> {
    let mut out = Luck {
        fights: 0,
        wins: 0,
        expected: 0.,
    };
    for f in curve {
        let Some([w, _, l]) = f.odds.filter(|o| o[0] + o[2] > 0) else {
            continue;
        };
        if !matches!(f.result.as_str(), "Win" | "Loss") {
            continue;
        }
        out.fights += 1;
        out.wins += usize::from(f.result == "Win");
        out.expected += f64::from(w) / f64::from(w + l);
    }
    (out.fights > 0).then_some(out)
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Lesson {
    pub kind: &'static str,
    pub title: String,
    pub detail: String,
    pub step: Option<usize>,
}
fn candidate(t: &Tape, earlier: &[(String, Tape)]) -> Option<Lesson> {
    if let Some(r) = t.highlights().into_iter().next() {
        let s = &t.steps[r.index];
        let copies = s.state.get(s.recommended).map_or(0, |c| s.state.copies(c));
        let (kind, title) = if copies >= 2 {
            ("triple", "Take the visible triple before refreshing")
        } else if s.action == "LEVEL" {
            ("level", "Check your board before leveling")
        } else {
            ("roll", "Keep enough gold to buy before you refresh")
        };
        // Only teach the gold rule when that refresh actually broke it.
        if kind != "roll" || crate::economy::Budget::new(&s.state).crosses_reserve {
            return Some(Lesson {
                kind,
                title: title.into(),
                detail: r.title,
                step: Some(r.index),
            });
        }
    }
    let score = t.scorecard(earlier);
    if let Some(p) = score.focus.and_then(|i| score.phases.get(i)) {
        return Some(Lesson {
            kind: "phase",
            title: format!(
                "Get stronger before {}",
                p.label.to_lowercase().trim_end_matches(" and later")
            ),
            detail: p.summary(),
            step: p.first_loss,
        });
    }
    None
}
/// A single takeaway from the newest game, noting whether it keeps coming up.
pub fn lesson(records: &[(String, Tape)]) -> Option<Lesson> {
    let (_, latest) = records.first()?;
    let mut out = candidate(latest, &records[1..])?;
    let recent = records
        .iter()
        .skip(1)
        .filter(|(_, t)| mode(t) == mode(latest))
        .take(9)
        .collect::<Vec<_>>();
    let repeats = recent
        .iter()
        .filter(|(_, t)| candidate(t, &[]).is_some_and(|l| l.kind == out.kind))
        .count();
    if out.kind != "phase" && repeats > 0 {
        out.detail += &format!(
            " This also came up in {repeats} of the {} games before it.",
            recent.len()
        );
    }
    Some(out)
}

fn board(s: &State) -> i64 {
    crate::decision::stats(&s.board)
}
#[derive(Clone, Debug, Default, Serialize)]
struct Checkpoint {
    /// Board size on this turn and whether the next two fights went well.
    boards: Vec<(i64, bool)>,
    next: [usize; 2],
    before: [usize; 2],
}
/// Finds the stretch of a game where this player's results usually drop.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Pace([BTreeMap<i32, Checkpoint>; 2]);
impl Pace {
    pub fn learn(records: &[(String, Tape)]) -> Self {
        let mut out = Self::default();
        for (_, t) in records {
            let book = match mode(t) {
                "duos" => &mut out.0[0],
                "solo" => &mut out.0[1],
                _ => continue,
            };
            let tally = |lo: i32, hi: i32| {
                t.fights
                    .range(lo..=hi)
                    .fold([0, 0], |[w, n], (_, r)| match r.as_str() {
                        "Win" => [w + 1, n + 1],
                        "Loss" => [w, n + 1],
                        _ => [w, n],
                    })
            };
            for turn in 5..=9 {
                let Some(step) = t.steps.iter().rev().find(|x| {
                    x.state.turn == turn && x.state.phase == "recruit" && !x.state.alternate
                }) else {
                    continue;
                };
                let next = tally(turn + 1, turn + 2);
                if next[1] == 0 {
                    continue;
                }
                let before = tally(turn - 2, turn);
                let c = book.entry(turn).or_default();
                c.boards.push((board(&step.state), next[0] * 2 >= next[1]));
                for i in 0..2 {
                    c.next[i] += next[i];
                    c.before[i] += before[i];
                }
            }
        }
        out
    }
    /// Speak up only at a known dip, with a board below the ones that held.
    pub fn warning(&self, s: &State) -> Option<String> {
        if s.phase != "recruit" || s.alternate {
            return None;
        }
        let c = self.0[usize::from(s.mode != "duos")].get(&s.turn)?;
        let rate = |[w, n]: [usize; 2]| w as f64 / n.max(1) as f64;
        if c.boards.len() < 6
            || c.next[1] < MIN_TURNS
            || c.before[1] < MIN_TURNS
            || rate(c.next) + 0.15 > rate(c.before)
        {
            return None;
        }
        let mut held = c
            .boards
            .iter()
            .filter(|b| b.1)
            .map(|b| b.0)
            .collect::<Vec<_>>();
        if held.len() < 3 {
            return None;
        }
        held.sort_unstable();
        let typical = held[held.len() / 2];
        let now = board(s);
        (now * 10 < typical * 9).then(|| {
            format!(
                "T{}–{} is your weak spot · won {} of {} · board {now} vs {typical} when it held",
                s.turn + 1,
                s.turn + 2,
                c.next[0],
                c.next[1]
            )
        })
    }
}

/// Manual rating and the last game before the current session.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub after: Option<String>,
    /// Starting and latest rating per mode, typed in by the player.
    pub ratings: BTreeMap<String, [i32; 2]>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recap {
    pub games: usize,
    pub wins: usize,
    pub top: usize,
    pub average: f64,
}
impl Session {
    const FILE: &'static str = "session.json";
    pub fn load(root: &Path) -> Self {
        fs::read(root.join(Self::FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        fs::write(root.join(Self::FILE), serde_json::to_vec(self)?)?;
        Ok(())
    }
    /// Newest-first games since the reset, or the latest play date by default.
    pub fn games<'a>(&self, games: &'a [crate::history::Finish]) -> &'a [crate::history::Finish] {
        let day = |g: &crate::history::Finish| g.start.get(..10).unwrap_or("").to_string();
        let n = match &self.after {
            Some(key) => games.iter().position(|g| g.start == *key),
            None => games
                .first()
                .map(day)
                .and_then(|d| games.iter().position(|g| day(g) != d)),
        };
        &games[..n.unwrap_or(games.len())]
    }
    pub fn recap(games: &[crate::history::Finish], mode: &str) -> Option<Recap> {
        let places = games
            .iter()
            .filter(|g| g.mode == mode && g.place > 0)
            .map(|g| g.place)
            .collect::<Vec<_>>();
        if places.is_empty() {
            return None;
        }
        let half = if mode == "duos" { 2 } else { 4 };
        Some(Recap {
            games: places.len(),
            wins: places.iter().filter(|p| **p == 1).count(),
            top: places.iter().filter(|p| **p <= half).count(),
            average: f64::from(places.iter().sum::<i32>()) / places.len() as f64,
        })
    }
}
/// Hide Solo-only panels for someone whose saved games are all Duos.
pub fn duos_only(games: &[crate::history::Finish]) -> bool {
    games.len() >= 5 && games.iter().all(|g| g.mode == "duos")
}

/// The last board seen in a recording, for recaps.
pub fn final_board(t: &Tape) -> Option<&Vec<Card>> {
    t.steps
        .iter()
        .rev()
        .map(|s| &s.state.board)
        .find(|b| !b.is_empty())
}
