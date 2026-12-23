//! Plays recruit turns with random legal actions.
//!
//! This is a stress test, not an opponent: it finds illegal positions and
//! measures how many turns the engine can play.
use super::{engine::*, power, rules::Rules, script::*, state::*};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use std::time::Instant;

/// Real dice. Every legal card is equally likely, because one player alone has
/// no shared pool. Whole lobbies draw from `lobby::Pool` instead.
pub struct Dice(StdRng);
impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(StdRng::seed_from_u64(seed))
    }
}
impl Chance for Dice {
    fn pick(&mut self, n: usize) -> usize {
        if n < 2 { 0 } else { self.0.gen_range(0..n) }
    }
    fn card(&mut self, options: &[Id], _: Place) -> Option<Id> {
        options.choose(&mut self.0).copied()
    }
}

/// Turn 1 with a full shop.
pub fn start(rules: &Rules, tribes: u16, chance: &mut dyn Chance) -> Player {
    let mut p = Player {
        hp: 30,
        tier: 1,
        gems: (1, 1),
        tribes,
        // The change to turn 1 takes one Gold off.
        upgrade: Some(UPGRADE[1] + 1),
        refresh_cost: 1,
        ..Default::default()
    };
    Engine::new(rules, &mut p, chance).next_turn();
    p
}
/// Actions worth trying. The engine still refuses the illegal ones.
pub fn actions(rules: &Rules, p: &Player) -> Vec<Act> {
    if !p.choices.is_empty() {
        return p.choices.iter().map(|u| Act::Pick(u.uid)).collect();
    }
    let mut out = vec![Act::Roll, Act::Level];
    out.extend(p.shop.iter().map(|u| Act::Buy(u.uid)));
    let targets: Vec<i32> = p
        .board
        .iter()
        .chain(&p.shop)
        .filter(|u| rules.get(u.id).minion())
        .map(|u| u.uid)
        .collect();
    for u in &p.hand {
        out.push(Act::Play(u.uid, 0, p.board.len() + 1));
        out.extend(targets.iter().map(|t| Act::Play(u.uid, *t, 1)))
    }
    out.extend(power::targets(rules, p).into_iter().map(Act::Power));
    let second = power::second_targets(rules, p).into_iter();
    out.extend(second.map(Act::Second));
    for u in &p.board {
        out.push(Act::Sell(u.uid));
        let eats = rules.get(u.id).script.eats();
        out.extend(
            (if eats { &p.shop } else { &p.board })
                .iter()
                .filter(|t| t.uid != u.uid)
                .map(|t| Act::Activate(u.uid, t.uid)),
        )
    }
    out
}
/// The first rule of the game that this position breaks.
pub fn broken(rules: &Rules, p: &Player) -> Option<String> {
    let mut ids: Vec<i32> = p.owned().chain(&p.shop).map(|u| u.uid).collect();
    ids.sort();
    let all = ids.len();
    ids.dedup();
    let dead = p.board.iter().find(|u| u.h <= 0);
    let odd = p.board.iter().find(|u| !rules.get(u.id).minion());
    if p.board.len() > BOARD {
        Some(format!("{} minions on the board", p.board.len()))
    } else if p.hand.len() > HAND {
        Some(format!("{} cards in hand", p.hand.len()))
    } else if p.shop.len() > BOARD {
        Some(format!("{} cards in the shop", p.shop.len()))
    } else if p.gold < 0 {
        Some(format!("{} Gold", p.gold))
    } else if !(1..=7).contains(&p.tier) {
        Some(format!("Tier {}", p.tier))
    } else if all != ids.len() {
        Some("One card in two places".into())
    } else if let Some(u) = dead {
        Some(format!("{} with {} Health", rules.get(u.id).name, u.h))
    } else {
        odd.map(|u| format!("{} on the board", rules.get(u.id).name))
    }
}
fn name(rules: &Rules, p: &Player, act: Act) -> String {
    let (Act::Buy(id)
    | Act::Play(id, ..)
    | Act::Sell(id)
    | Act::Activate(id, _)
    | Act::Move(id, _)
    | Act::Pass(id)
    | Act::Pick(id)) = act
    else {
        return format!("{act:?}");
    };
    let u = p
        .owned()
        .chain(&p.shop)
        .chain(&p.choices)
        .find(|u| u.uid == id);
    let kind = format!("{act:?}");
    let kind = kind.split('(').next().unwrap_or_default();
    format!("{kind} {}", u.map_or("?", |u| &rules.get(u.id).name))
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub games: usize,
    pub turns: usize,
    pub actions: usize,
    /// Illegal positions, with the action that led there.
    pub broken: Vec<String>,
    pub seconds: f64,
}
/// Plays games of up to `turns` turns until the hero dies or time runs out.
pub fn random_games(rules: &Rules, games: usize, turns: i32, seed: u64) -> Tally {
    let clock = Instant::now();
    let mut out = Tally {
        games,
        ..Default::default()
    };
    for g in 0..games as u64 {
        let mut dice = Dice::new(seed.wrapping_add(g));
        let mut p = start(rules, 0, &mut dice);
        // Game-long counters and the Timewarped Tavern belong to a whole game.
        p.counting = true;
        while p.turn <= turns && p.hp + p.armor > 0 {
            for _ in 0..60 {
                let options = actions(rules, &p);
                // Turns end by themselves, but never with a choice open.
                if p.choices.is_empty() && dice.pick(20) == 0 {
                    break;
                }
                let act = options[dice.pick(options.len())];
                let mut next = p.clone();
                if Engine::new(rules, &mut next, &mut dice).apply(act).is_err() {
                    continue;
                }
                let old = std::mem::replace(&mut p, next);
                out.actions += 1;
                if let Some(why) = broken(rules, &p) {
                    out.broken
                        .push(format!("Turn {} {}: {why}", p.turn, name(rules, &old, act)));
                    break;
                }
            }
            p.shut();
            p.fight = [Fight::Win, Fight::Loss, Fight::Tie][dice.pick(3)];
            Engine::new(rules, &mut p, &mut dice).next_turn();
            out.turns += 1;
            if let Some(why) = broken(rules, &p) {
                out.broken.push(format!("Turn {} start: {why}", p.turn));
                break;
            }
        }
    }
    out.seconds = clock.elapsed().as_secs_f64();
    out
}
