//! Approximate opportunity costs. Never manufacture an unseen shop or partner hand.
use crate::{
    log::Seen,
    model::*,
    planner::{self, Partner},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OptionScore {
    pub text: String,
    pub reason: String,
    pub sequence: Vec<String>,
    pub points: f64,
    pub gold_left: i32,
    pub board_delta: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Comparison {
    pub confidence: String,
    pub choices: Vec<OptionScore>,
}
impl Comparison {
    pub fn headline(&self) -> String {
        match self.choices.get(1) {
            Some(alt) => format!("{} · vs {}", self.confidence, alt.text),
            None => self.confidence.clone(),
        }
    }
}
pub fn stats(b: &[Card]) -> i64 {
    b.iter()
        .map(|c| i64::from(c.attack.max(0)) + i64::from(c.health.max(0)))
        .sum()
}

/// Copies of one minion in the shared pool, by tier. Priors, not server counts.
const POOL: [i32; 8] = [0, 16, 14, 12, 10, 8, 6, 4];
pub fn pool_size(tier: i32) -> Option<i32> {
    (1..=7).contains(&tier).then(|| POOL[tier as usize])
}

#[derive(Default)]
pub struct Pool {
    pub total: i32,
    pub targets: i32,
    pub names: usize,
    pub slots: usize,
    pub held: i32,
    pub newly_unlocked: usize,
    pub upgrades: i32,
}
impl Pool {
    // Sampling without replacement within one refresh. Tier weights are priors,
    // not server counts. The old shop is returned before sampling.
    pub fn chance(&self) -> f64 {
        self.probability(self.targets)
    }
    pub fn probability(&self, hits: i32) -> f64 {
        let mut miss = 1.;
        for i in 0..(self.slots as i32).min(self.total) {
            miss *= 1. - (hits as f64 / (self.total - i) as f64).min(1.);
        }
        1. - miss
    }
    pub fn estimate(s: &State, cat: &Catalog, build: Option<&Build>, pairs: bool) -> Self {
        let mut out = Self {
            slots: s.shop.iter().filter(|c| c.minion()).count(),
            ..Default::default()
        };
        let mut held = std::collections::HashMap::<&str, i32>::new();
        for c in s.owned().filter(|c| c.minion()) {
            *held.entry(&c.name).or_default() += if c.golden { 3 } else { 1 };
        }
        let floor = s
            .board
            .iter()
            .filter(|c| planner::sale_guard(s, c, build).is_none())
            .map(|c| c.attack + c.health)
            .min();
        for d in cat.cards.values().filter(|d| {
            d.is_pool_minion && (1..=7).contains(&d.tier) && d.tier <= s.tavern_tier + 1
        }) {
            if !s.available_tribes.is_empty()
                && !d.tribes.is_empty()
                && !d
                    .tribes
                    .iter()
                    .any(|t| t == "ALL" || s.available_tribes.contains(t))
            {
                continue;
            }
            let own = held.get(d.name.as_str()).copied().unwrap_or(0);
            let known = s
                .scouted_copies
                .get(&d.name)
                .copied()
                .unwrap_or(0)
                .clamp(0, 100);
            let weight = POOL[d.tier as usize];
            let mut left = (weight - own - known).max(0);
            // A missing tribe is weak evidence only. Specials can add off-tribe cards.
            if s.available_tribes.is_empty()
                && s.observed_tribes.len() >= 4
                && !d.tribes.is_empty()
                && !d
                    .tribes
                    .iter()
                    .any(|t| t == "ALL" || s.observed_tribes.contains(t))
            {
                left = (left + 2) / 3;
            }
            let core = own == 0 && build.is_some_and(|b| b.engines.contains(&d.name));
            if d.tier > s.tavern_tier {
                if core && left > 0 {
                    out.newly_unlocked += 1
                }
                continue;
            }
            out.total += left;
            if (s.board.len() < 7 && d.attack + d.health >= 2 * s.tavern_tier + 3)
                || (s.board.len() == 7 && floor.is_some_and(|m| d.attack + d.health >= m + 5))
            {
                out.upgrades += left;
            }
            if core
                || (pairs
                    && own == 2
                    && s.owned()
                        .filter(|c| c.unlocked_minion() && !c.golden && c.name == d.name)
                        .count()
                        == 2)
            {
                out.held += known;
                out.targets += left;
                out.names += usize::from(left > 0);
            }
        }
        out
    }
}

// End-of-turn scaling proxy in planner points. Require the engine and support
// together and value two ticks at declining weight, never claim free stats.
pub fn retained_gain(s: &State) -> i64 {
    s.board
        .iter()
        .filter_map(|c| s.stat_growth.get(&c.entity_id))
        .map(|g| (*g).clamp(0, 100000))
        .sum()
}
pub fn scaling(s: &State, cat: &Catalog) -> (usize, f64) {
    let Some((b, _)) = planner::fit(&s.board, cat) else {
        return (0, (retained_gain(s) as f64 * 0.025).min(1.));
    };
    let cores = s
        .board
        .iter()
        .filter(|c| b.engines.contains(&c.name))
        .count();
    let support = s
        .board
        .iter()
        .filter(|c| !b.engines.contains(&c.name) && planner::synergy(c, b) > 0)
        .count();
    let rate = (cores.min(3) * support.min(4)) as f64 * 0.22;
    (
        cores,
        (retained_gain(s) as f64 * 0.025).min(1.) + rate * if s.hp() <= 15 { 0.45 } else { 1.7 },
    )
}

pub fn team_plan(s: &State, p: &Partner) -> Option<String> {
    let a = p.seen?;
    if s.mode != "duos" || !(1..=2).contains(&(s.turn - a.turn)) {
        return None;
    }
    let lead = if s.hp() <= 15 {
        "Stabilize together"
    } else if a.tier > s.tavern_tier {
        "Partner ahead in tier · cover this fight"
    } else if a.tier < s.tavern_tier {
        "Hold tempo while partner catches up"
    } else {
        "Level on different turns"
    };
    let target = s
        .hand
        .iter()
        .filter(|c| c.passable && c.safe_to_play())
        .map(|c| (c, 1))
        .chain(
            s.shop
                .iter()
                .filter(|_| s.hand.len() < 10)
                .map(|c| (c, c.cost + 1)),
        )
        .filter(|(c, cost)| c.minion() && !c.golden && *cost <= s.gold && s.copies(c) == 0)
        .filter_map(|(c, cost)| {
            let triple = c.ally_triple
                || p.live.map_or_else(
                    || {
                        a.board
                            .iter()
                            .filter(|x| !x.golden && x.name == c.name)
                            .count()
                    },
                    |l| l.copies(&c.name),
                ) >= 2;
            (triple || p.build.is_some_and(|b| b.engines.contains(&c.name)))
                .then_some((triple, c, cost))
        })
        .max_by_key(|(triple, _, cost)| (*triple, -cost));
    let mut text = if p.live.is_some() {
        format!("{lead}. Ally is tier {} now.", a.tier)
    } else {
        format!("{lead}. Ally was tier {} on turn {}.", a.tier, a.turn)
    };
    if let Some((triple, c, cost)) = target {
        text += &format!(
            " · {} for {} costs {cost}g with pass ({}g left). Check portal and partner space.",
            c.name,
            if triple {
                "possible triple"
            } else {
                "partner engine"
            },
            s.gold - cost
        )
    }
    Some(text)
}

/// Stress case from two distinct sightings. Keep keywords and slots unchanged.
pub fn project(turn: i32, past: &Seen, current: &Seen) -> Option<Seen> {
    let age = turn - current.turn;
    let gap = current.turn - past.turn;
    if !(1..=2).contains(&age)
        || !(1..=6).contains(&gap)
        || past.board.is_empty()
        || current.board.is_empty()
        || past.hero != current.hero
    {
        return None;
    }
    let mut names = past.board.iter().map(|c| &c.name).collect::<Vec<_>>();
    let mut shared = 0;
    for c in &current.board {
        if !c.name.is_empty()
            && let Some(i) = names.iter().position(|x| **x == c.name)
        {
            names.swap_remove(i);
            shared += 1;
        }
    }
    if shared * 3 < 2 * past.board.len().max(current.board.len()) {
        return None;
    }
    let now = stats(&current.board);
    let delta = ((now - stats(&past.board)) * i64::from(age) / i64::from(gap)).min(now / 3);
    if delta <= 0 {
        return None;
    }
    let mut enemy = current.clone();
    let n = enemy.board.len() as i64;
    for (i, c) in enemy.board.iter_mut().enumerate() {
        let plus = (delta / n + i64::from((i as i64) < delta % n)) as i32;
        c.attack = c.attack.saturating_add(plus / 2);
        c.health = c.health.saturating_add(plus - plus / 2);
    }
    Some(enemy)
}

// Learn how often a paid refresh is followed by a purchase before the next
// refresh. Count only observed follow-ups. This describes behavior, not wins.
#[derive(Default, Clone, Serialize)]
pub struct Habits {
    pub samples: [[(usize, usize); 2]; 2],
}
impl Habits {
    pub fn learn(&mut self, t: &crate::coach::Tape) {
        for (i, step) in t.steps.iter().enumerate() {
            let s = &step.state;
            if step.action != "ROLL"
                || !matches!(s.mode.as_str(), "solo" | "duos")
                || planner::refresh_price(s) == 0
            {
                continue;
            }
            let Some(next) = t.steps[i + 1..]
                .iter()
                .take_while(|x| x.state.turn == s.turn)
                .find(|x| matches!(x.action.as_str(), "BUY" | "ROLL" | "LEVEL" | "FREEZE"))
            else {
                continue;
            };
            let (buys, n) = &mut self.samples[usize::from(s.mode == "solo")]
                [usize::from(crate::economy::Budget::new(s).crosses_reserve)];
            *buys += usize::from(next.action == "BUY");
            *n += 1;
        }
    }
    pub fn hint(&self, s: &State) -> Option<String> {
        let b = crate::economy::Budget::new(s);
        let (buys, n) = self.samples[usize::from(s.mode == "solo")][usize::from(b.crosses_reserve)];
        if n < 8 || planner::refresh_price(s) == 0 {
            return None;
        }
        Some(format!(
            "Your {} history · bought next on {buys}/{n} similar paid refreshes",
            s.mode
        ))
    }
}
