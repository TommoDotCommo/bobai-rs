//! Sends recorded boards against simulated ones of the same turn. A player can
//! look strong against its own kind and still lose to people, and this shows on
//! which turns.
use super::{
    bots::Brain,
    lobby::{self, Lobby, SEATS, TEAMS},
    rules::Rules,
};
use crate::{coach::Tape, combat::clash, log::Seen, model::Catalog};
use rand::{Rng, SeedableRng, rngs::StdRng};
use rayon::prelude::*;
use std::collections::BTreeMap;

type Team = [Seen; 2];
/// Recorded boards of one turn, either of the user's team or of its opponents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    pub teams: usize,
    /// Attack plus Health of an average team.
    pub stats: f64,
    /// Share of fights won against the simulated teams. A tie counts half.
    pub won: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub turn: i32,
    /// Simulated teams that were still playing.
    pub teams: usize,
    pub stats: f64,
    pub tier: f64,
    pub recorded: [Side; 2],
}
/// Fights for each recorded team.
const FIGHTS: usize = 300;

fn stats(teams: &[Team]) -> f64 {
    let all = teams.iter().flatten().flat_map(|s| &s.board);
    let sum: i64 = all.map(|c| i64::from(c.attack) + i64::from(c.health)).sum();
    sum as f64 / teams.len().max(1) as f64
}
/// Boards of whole simulated games as they go into their fights, by turn.
fn simulated<'b>(
    rules: &Rules,
    cat: &Catalog,
    games: usize,
    make: impl Fn(usize, u64) -> Box<dyn Brain + 'b> + Sync,
) -> BTreeMap<i32, Vec<Team>> {
    let game = |g: u64| {
        let seed = 5 + g * 7919;
        let mut brains: Vec<_> = (0..SEATS)
            .map(|s| make(s, seed.wrapping_mul(31).wrapping_add(s as u64 + 1)))
            .collect();
        let mut lobby = Lobby::new(rules, cat, seed);
        let mut out = vec![];
        loop {
            let round = lobby.open();
            lobby.others(&round, None, &mut brains);
            for t in (0..TEAMS).filter(|t| lobby.teams[*t].place == 0) {
                let two = [&lobby.players[t * 2], &lobby.players[t * 2 + 1]];
                out.push((round.turn, two.map(|p| lobby::seen(p, rules, cat, None))))
            }
            if !lobby.close(round) {
                return out;
            }
        }
    };
    let all: Vec<_> = (0..games as u64).into_par_iter().map(game).collect();
    let mut out = BTreeMap::<i32, Vec<Team>>::new();
    for (turn, team) in all.into_iter().flatten() {
        out.entry(turn).or_default().push(team)
    }
    out
}
fn duel(cat: &Catalog, recorded: &[Team], against: &[Team]) -> Side {
    let one = |n: usize| {
        let mut rng = StdRng::seed_from_u64(n as u64);
        let a = &recorded[n % recorded.len()];
        let b = &against[rng.gen_range(0..against.len())];
        // Either partner may fight first.
        let [i, j] = [(); 2].map(|_| usize::from(rng.gen_bool(0.5)));
        match clash([[&a[i], &a[1 - i]], [&b[j], &b[1 - j]]], cat, &mut rng).winner {
            None => 0.5,
            Some(0) => 1.,
            Some(_) => 0.,
        }
    };
    let n = recorded.len() * FIGHTS;
    let won: f64 = (0..n).into_par_iter().map(one).sum();
    Side {
        teams: recorded.len(),
        stats: stats(recorded),
        won: won / n as f64,
    }
}
pub fn run<'b>(
    rules: &Rules,
    cat: &Catalog,
    tapes: &[(String, Tape)],
    games: usize,
    make: impl Fn(usize, u64) -> Box<dyn Brain + 'b> + Sync,
) -> Vec<Row> {
    let row = |(turn, sims): (i32, Vec<Team>)| {
        let recorded = [0, 2].map(|at| {
            let four = tapes.iter().filter_map(|t| t.1.teams.get(&turn));
            let teams = four.map(|f| [f[at].clone(), f[at + 1].clone()]);
            let teams: Vec<Team> = teams
                .filter(|t| t.iter().any(|s| !s.board.is_empty()))
                .collect();
            if teams.is_empty() {
                return Side::default();
            }
            duel(cat, &teams, &sims)
        });
        Row {
            turn,
            teams: sims.len(),
            stats: stats(&sims),
            tier: sims
                .iter()
                .flatten()
                .map(|s| f64::from(s.tier))
                .sum::<f64>()
                / (2 * sims.len()) as f64,
            recorded,
        }
    };
    simulated(rules, cat, games, make)
        .into_iter()
        .map(row)
        .collect()
}
