//! Local checks against recorded outcomes. A wave transition is weaker evidence
//! than the actual team result, especially if a non-attacking board is replaced.
use crate::{coach::Tape, combat, model::Catalog};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
pub struct Review {
    pub version: String,
    pub games: usize,
    pub waves: usize,
    pub simulated: usize,
    pub transitions: usize,
    pub teams: usize,
    pub checked: usize,
    pub blockers: BTreeMap<String, usize>,
    pub flags: Vec<Flag>,
}
#[derive(Serialize, Deserialize)]
pub struct Flag {
    pub game: String,
    pub turn: i32,
    pub detail: String,
}
impl Review {
    fn check(&mut self, game: &str, turn: i32, kind: &str, odds: [i32; 3], result: usize) {
        if odds[result] == 0 {
            self.flags.push(Flag {
                game: game.to_owned(),
                turn,
                detail: format!(
                    "{kind} · {} · model {}% win / {}% tie / {}% loss",
                    ["win", "tie", "loss"][result],
                    odds[0],
                    odds[1],
                    odds[2]
                ),
            });
        }
    }
    pub fn run(records: &[(String, Tape)], cat: &Catalog) -> Self {
        let mut r = Self {
            games: records.len(),
            version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        };
        for (game, t) in records {
            for (&turn, boards) in &t.teams {
                let result = match t.fights.get(&turn).map(String::as_str) {
                    Some("Win") => 0,
                    Some("Loss") => 2,
                    _ => continue,
                };
                r.teams += 1;
                if let Some(e) = combat::team_forecast(boards.each_ref(), cat, true, 800, 0, 0) {
                    r.checked += 1;
                    r.check(game, turn, "Team result", e.odds, result);
                }
            }
            for (i, w) in t.waves.iter().enumerate() {
                r.waves += 1;
                let Some(odds) = combat::captured_odds(w, cat, 320) else {
                    let reason = combat::wave_blockers(&w.left)
                        .chain(combat::wave_blockers(&w.right))
                        .next()
                        .unwrap_or("Missing board");
                    *r.blockers.entry(reason.to_string()).or_default() += 1;
                    continue;
                };
                r.simulated += 1;
                let turn = w.left.turn;
                let Some(next) = t
                    .waves
                    .get(i + 1)
                    .filter(|v| v.left.turn == turn && v.right.turn == turn)
                else {
                    continue;
                };
                if [&w.left, &w.right, &next.left, &next.right]
                    .iter()
                    .any(|s| s.hero.is_empty())
                {
                    continue;
                }
                let outcome = match (w.ours == next.ours, w.right.hero == next.right.hero) {
                    (true, false) => 0,
                    (false, false) => 1,
                    (false, true) => 2,
                    _ => continue,
                };
                r.transitions += 1;
                r.check(game, turn, "Inferred handoff", odds, outcome);
            }
        }
        r
    }
    pub fn summary(&self) -> String {
        format!(
            "{} games · {}/{} waves simulated · {}/{} decisive teams checked · {} handoffs checked · {} to review",
            self.games,
            self.simulated,
            self.waves,
            self.checked,
            self.teams,
            self.transitions,
            self.flags.len()
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        log::{Seen, Wave},
        model::Card,
    };
    #[test]
    fn team_outcome_is_not_the_opening_duel() {
        let side = |hero: &str, n| Seen {
            hero: hero.into(),
            turn: 2,
            board: vec![Card {
                name: "Body".into(),
                attack: n,
                health: n,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut t = Tape::default();
        t.waves.push(Wave {
            ours: true,
            left: side("A", 1),
            right: side("B", 5),
        });
        t.waves.push(Wave {
            ours: false,
            left: side("C", 20),
            right: side("B", 5),
        });
        t.fights.insert(2, "Win".into());
        t.teams
            .insert(2, [side("A", 1), side("C", 20), side("B", 5), side("D", 2)]);
        let r = Review::run(&[("game".into(), t)], &Catalog::default());
        assert_eq!((r.checked, r.transitions, r.flags.len()), (1, 1, 0));
    }
}
