//! What a minion does for the rest of its board.
//!
//! Attack, Health and keywords are easy to count. How well a minion works with
//! others is not: the text of a card does not say it. So `learn` plays simulated
//! games in which every player likes other cards, and works out what each card on
//! a board added to the growth of that board and to the final place. The numbers
//! are in `data/growth.json`. A card that is not in there counts as average.
use super::{
    bots::{Brain, Greedy},
    engine::Act,
    lobby::{SEATS, Twist, play},
    rules::Rules,
    script::Id,
    state::Player,
};
use crate::model::Catalog;
use rand::{Rng, SeedableRng, rngs::StdRng};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// A share of the other minions' stats: on turn 3 and from turn 10 on, each time
/// first with `USUAL` friends of the same type and then what every further `USUAL`
/// friends add.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Growth(pub [f64; 4]);
const EARLY: i32 = 3;
const LATE: i32 = 10;
const USUAL: f64 = 3.;
/// A golden minion does up to twice as much, but it was three cards.
const GOLDEN: f64 = 1.5;

/// 0 on the first turns, 1 on the last ones.
pub(super) fn late(turn: i32) -> f64 {
    (f64::from(turn - EARLY) / f64::from(LATE - EARLY)).clamp(0., 1.)
}
/// How much each of the four numbers counts in this situation.
fn parts(turn: i32, friends: usize) -> [f64; 4] {
    let late = late(turn);
    let more = friends as f64 / USUAL - 1.;
    [1. - late, (1. - late) * more, late, late * more]
}
impl Growth {
    pub fn share(&self, turn: i32, friends: usize) -> f64 {
        let parts = parts(turn, friends);
        self.0.iter().zip(parts).map(|(v, part)| v * part).sum()
    }
    pub(super) fn golden(self) -> Self {
        Self(self.0.map(|v| v * GOLDEN))
    }
}
/// What was learned so far, by the name of the card.
pub(super) fn table() -> BTreeMap<String, Growth> {
    let all: BTreeMap<String, [f64; 4]> =
        serde_json::from_str(include_str!("../../data/growth.json")).unwrap_or_default();
    all.into_iter().map(|(k, v)| (k, Growth(v))).collect()
}

/// Turns until the growth is measured.
const AHEAD: usize = 2;
/// How far the likings of two players differ.
const TASTE: f64 = 0.08;
/// Few boards with a card say little. This many count as much as knowing nothing.
const DOUBT: f64 = 100.;
/// The usual error of both forecasts: growth in logarithms, and places.
const NOISE: [f64; 2] = [0.12, 1.2];
/// How much the place counts beside growth. Growth alone builds the largest boards
/// but loses too much Health on the way. With both in full, late boards are smaller.
const PLACE: f64 = 0.25;
/// What a minion adds goes on after the turns that were measured.
const LONGER: f64 = 1.3;
/// The first rounds change what the players like, so they count less in the end.
const SETTLED: usize = 2;
/// Numbers per board besides its cards: the turn, its strength then, and its Tier.
const REST: usize = 3 * 20;

/// What one player thinks of a card.
fn taste(g: &Growth, dice: &mut StdRng) -> Growth {
    // The sum of four throws lies on a bell curve.
    let sum: f64 = (0..4).map(|_| dice.gen_range(-0.5..0.5)).sum();
    let like = sum * 3_f64.sqrt() * TASTE;
    let [a, b, c, d] = g.0;
    Growth([a + like, b, c + like, d])
}
/// Plays like `Greedy`, but with its own idea of what cards are good for.
struct Curious<'a> {
    rules: &'a Rules,
    greedy: Greedy,
}
impl Brain for Curious<'_> {
    fn act(&mut self, _: &Rules, me: &Player, partner: &Player) -> Option<Act> {
        self.greedy.act(self.rules, me, partner)
    }
}
/// The sums behind a least squares fit of two forecasts from the same numbers.
struct Fit {
    size: usize,
    square: Vec<f64>,
    goals: [Vec<f64>; 2],
    boards: usize,
}
impl Fit {
    fn new(size: usize) -> Self {
        Self {
            size,
            square: vec![0.; size * size],
            goals: [vec![0.; size], vec![0.; size]],
            boards: 0,
        }
    }
    fn add(&mut self, x: &[(usize, f64)], goals: [f64; 2]) {
        for (i, v) in x {
            for (j, w) in x {
                self.square[i * self.size + j] += v * w
            }
            for (sums, goal) in self.goals.iter_mut().zip(goals) {
                sums[*i] += v * goal
            }
        }
        self.boards += 1
    }
    fn join(mut self, other: Self) -> Self {
        let add = |a: &mut Vec<f64>, b: &[f64]| a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
        add(&mut self.square, &other.square);
        for (a, b) in self.goals.iter_mut().zip(&other.goals) {
            add(a, b)
        }
        self.boards += other.boards;
        self
    }
    /// The best weights for one goal, held back by `ridge`. By Cholesky, row by row.
    fn solve(&self, goal: usize, ridge: impl Fn(usize) -> f64) -> Vec<f64> {
        let n = self.size;
        let mut l = self.square.clone();
        for i in 0..n {
            l[i * n + i] += ridge(i)
        }
        for j in 0..n {
            let (head, tail) = l.split_at_mut((j + 1) * n);
            let row = &mut head[j * n..];
            let taken: f64 = row[..j].iter().map(|x| x * x).sum();
            row[j] = (row[j] - taken).max(1e-9).sqrt();
            let (row, root) = (&head[j * n..j * n + j], head[j * n + j]);
            tail.par_chunks_mut(n).for_each(|r| {
                let taken: f64 = r[..j].iter().zip(row).map(|(a, b)| a * b).sum();
                r[j] = (r[j] - taken) / root
            })
        }
        let mut y = self.goals[goal].clone();
        for i in 0..n {
            let taken: f64 = (0..i).map(|k| l[i * n + k] * y[k]).sum();
            y[i] = (y[i] - taken) / l[i * n + i]
        }
        for i in (0..n).rev() {
            let taken: f64 = (i + 1..n).map(|k| l[k * n + i] * y[k]).sum();
            y[i] = (y[i] - taken) / l[i * n + i]
        }
        y
    }
}
/// Learns the table from scratch. Every round starts from what the last one found.
///
/// The result goes to `data/growth.json`. It takes about 8 rounds of 12,000 games.
pub fn learn(cat: &Catalog, rounds: usize, games: usize, mut tell: impl FnMut(String)) -> String {
    // The referee counts strength without what was learned, or it would find that again.
    let mut plain = Rules::new(cat);
    plain.like(|_| Growth::default());
    let slots: BTreeMap<&str, usize> = {
        let all = plain.cards.iter().filter(|d| d.minion() && !d.golden);
        let names: std::collections::BTreeSet<&str> = all
            .filter(|d| d.pool || d.warp)
            .map(|d| d.name.as_str())
            .collect();
        names.into_iter().zip(0..).collect()
    };
    let cards = slots.len();
    let mut found = vec![Growth::default(); cards];
    for round in 0..rounds as u64 {
        let size = 4 * cards + REST;
        let fit = (0..games)
            .into_par_iter()
            .with_min_len(games.div_ceil(16))
            .fold(
                || (Fit::new(size), [(); SEATS].map(|_| Rules::new(cat))),
                |(mut fit, mut minds), game| {
                    let seed = (round * 10_000_000 + game as u64 + 1).wrapping_mul(7919);
                    let mut dice = StdRng::seed_from_u64(!seed);
                    // Everyone likes other cards in every game. A few likings shared by
                    // many players would pass for the worth of the cards.
                    for rules in &mut minds {
                        let likes: Vec<Growth> =
                            found.iter().map(|g| taste(g, &mut dice)).collect();
                        rules.like(|name| slots.get(name).map(|n| likes[*n]).unwrap_or_default())
                    }
                    let mut brains: Vec<Box<dyn Brain>> = (minds.iter().zip(1..))
                        .map(|(rules, seat)| -> Box<dyn Brain> {
                            let greedy = Greedy::new(seed.wrapping_mul(31).wrapping_add(seat));
                            Box::new(Curious { rules, greedy })
                        })
                        .collect();
                    let end = play(&plain, cat, &mut brains, seed, Twist::default());
                    // The last turns have no later boards to compare with.
                    let turns = end.shapes.iter().zip(end.shapes.iter().skip(AHEAD));
                    for (t, (row, later)) in turns.enumerate().take(16).skip(2) {
                        for s in row {
                            // Whoever is out by then has not grown. Without them, cards that
                            // are too slow to survive with would look good.
                            let next = later.iter().find(|n| n.seat == s.seat);
                            let growth = next.map_or(0., |n| n.might - s.might);
                            let place = end.places[s.seat / 2] as f64;
                            let x = numbers(&plain, &slots, t as i32 + 1, s);
                            fit.add(&x, [growth, -place])
                        }
                    }
                    drop(brains);
                    (fit, minds)
                },
            )
            .map(|(fit, _)| fit)
            .reduce(|| Fit::new(size), Fit::join);
        let [growth, place] = [0, 1].map(|goal| {
            fit.solve(goal, |i| match i < 4 * cards {
                true => NOISE[goal] * DOUBT,
                false => 0.001,
            })
        });
        // A place counts as much as the stronger board that usually earns it.
        let price = |turns: [usize; 3]| {
            let all = turns.map(|t| place[4 * cards + 20 + t].max(0.1));
            all.iter().sum::<f64>() / 3.
        };
        let price = [price([3, 4, 5]), price([8, 9, 10])];
        // From then on every round counts the same, which evens out the luck.
        let step = 1. / (round as usize + 1).saturating_sub(SETTLED).max(2) as f64;
        let mut moved = 0.;
        for (n, g) in found.iter_mut().enumerate() {
            for (k, old) in g.0.iter_mut().enumerate() {
                let i = k * cards + n;
                let change = growth[i] + PLACE * place[i] / price[k / 2] - *old;
                moved += change.powi(2);
                *old += step * change
            }
        }
        let moved = (moved / (4 * cards) as f64).sqrt();
        tell(format!(
            "round {} · {} boards · {cards} cards · changed by {moved:.3}",
            round + 1,
            fit.boards
        ));
    }
    let lines: Vec<String> = (slots.iter())
        .map(|(name, n)| (name, found[*n].0.map(|v| v * LONGER)))
        .filter(|(_, v)| v.iter().any(|v| v.abs() >= 0.0005))
        .map(|(name, [a, b, c, d])| {
            let name = serde_json::Value::from(*name);
            format!("{name}: [{a:.3}, {b:.3}, {c:.3}, {d:.3}]")
        })
        .collect();
    format!("{{\n  {}\n}}\n", lines.join(",\n  "))
}
/// One board as numbers: its cards, then the turn, its strength and its Tier.
fn numbers(
    rules: &Rules,
    slots: &BTreeMap<&str, usize>,
    turn: i32,
    s: &super::lobby::Shape,
) -> Vec<(usize, f64)> {
    let cards = slots.len();
    let t = turn as usize - 1;
    let mut x = BTreeMap::from([
        (4 * cards + t, 1.),
        (4 * cards + 20 + t, s.might),
        (4 * cards + 40 + s.tier as usize, 1.),
    ]);
    for (n, (id, golden)) in s.cards.iter().enumerate() {
        let d = rules.get(*id);
        let Some(slot) = slots.get(d.name.as_str()) else {
            continue;
        };
        let kin = |o: Id| rules.get(o).tribes & d.tribes != 0;
        let friends = (s.cards.iter().enumerate())
            .filter(|(i, o)| *i != n && kin(o.0))
            .count();
        let much = if *golden { GOLDEN } else { 1. };
        for (k, part) in parts(turn, friends).into_iter().enumerate() {
            if part != 0. {
                *x.entry(k * cards + slot).or_default() += part * much
            }
        }
    }
    x.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_moves_from_early_to_late_and_with_friends() {
        let g = Growth([0.4, 0.2, 0.1, -0.1]);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
        near(g.share(1, 3), 0.4);
        near(g.share(3, 6), 0.6);
        near(g.share(10, 3), 0.1);
        near(g.share(14, 0), 0.2);
        near(g.golden().share(10, 3), 0.15);
        assert_eq!(Growth::default().share(7, 5), 0.);
    }
    #[test]
    fn the_learned_table_can_be_read() {
        let all = table();
        assert!(all.len() > 300);
        assert!(all.values().all(|g| g.0.iter().all(|v| v.abs() < 2.)));
    }
    #[test]
    fn a_fit_finds_the_weights_again() {
        const WANT: [[f64; 3]; 2] = [[1., -2., 0.5], [0., 3., 1.]];
        let mut fit = Fit::new(3);
        let mut dice = StdRng::seed_from_u64(1);
        for _ in 0..400 {
            let x: Vec<(usize, f64)> = (0..3).map(|i| (i, dice.gen_range(-1.0..1.0))).collect();
            fit.add(
                &x,
                WANT.map(|w| x.iter().zip(w).map(|((_, v), w)| w * v).sum()),
            )
        }
        for (goal, want) in WANT.iter().enumerate() {
            let got = fit.solve(goal, |_| 1e-6);
            assert!(
                got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3),
                "{got:?}"
            );
        }
        // Little to go on, so it stays close to zero.
        assert!(fit.solve(0, |_| 1e6)[1].abs() < 0.01);
    }
}
