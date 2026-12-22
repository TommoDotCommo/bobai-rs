//! Local checks against recorded outcomes. A wave transition is weaker evidence
//! than the actual team result, especially if a non-attacking board is replaced.
use crate::{coach::Tape, combat, model::Catalog};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Review {
    pub version: String,
    pub games: usize,
    pub waves: usize,
    pub simulated: usize,
    pub transitions: usize,
    #[serde(default)]
    pub stalemates: usize,
    pub teams: usize,
    pub checked: usize,
    pub blockers: BTreeMap<String, usize>,
    pub flags: Vec<Flag>,
    #[serde(default)]
    pub diagnoses: Vec<Flag>,
    #[serde(default)]
    pub calibration: crate::validation::Calibration,
    #[serde(default)]
    pub regression: crate::regression::Summary,
    // Kept only on cached single-game reports, never combined across matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) reproduced: Vec<(i32, Option<usize>)>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Flag {
    pub game: String,
    pub turn: i32,
    pub detail: String,
    #[serde(default)]
    pub wave: Option<usize>,
}
// Older tapes store display strings, e.g. "Enemy 3 · Wintergrasp Ghoul 129/32 T S R".
// Report what appeared later without assuming whether it was summoned or omitted.
fn later_card(t: &Tape, wave: &crate::log::Wave, number: usize) -> Option<String> {
    for (n, hit) in t
        .attacks
        .iter()
        .filter(|a| a.turn == wave.left.turn && a.wave == number && a.ours == wave.ours)
        .enumerate()
    {
        for (friendly, description) in [
            (hit.friendly, &hit.attacker),
            (!hit.friendly, &hit.defender),
        ] {
            let Some((_, body)) = description.split_once(" · ") else {
                continue;
            };
            let Some(name) = crate::combat_lab::card_name(body) else {
                continue;
            };
            let side = if friendly { &wave.left } else { &wave.right };
            if !name.is_empty() && !side.board.iter().any(|c| c.name == name) {
                return Some(format!(
                    "Exchange {} · {} · {name} appears during combat, absent at wave start",
                    n + 1,
                    side.hero
                ));
            }
        }
    }
    None
}

pub(crate) fn stall_explains(stalls: i32, ours: bool, enemy: bool, outcome: usize) -> bool {
    stalls > 0 && matches!((ours, enemy, outcome), (true, false, 2) | (false, true, 0))
}

// Compare only the observed wave with its own attacks. The closest prefix
// is evidence for investigation, never a proof of the cause of a team loss.
fn diagnose(
    t: &Tape,
    cat: &Catalog,
    game: &str,
    turn: i32,
    only: Option<usize>,
    summary: String,
) -> Flag {
    let mut note = "No comparable attack sequence recorded".to_owned();
    let mut wave = only;
    for (i, w) in t.waves.iter().filter(|w| w.left.turn == turn).enumerate() {
        let n = i + 1;
        if only.is_some_and(|j| j != n) {
            continue;
        }
        let hits = t
            .attacks
            .iter()
            .filter(|h| h.turn == turn && h.wave == n && h.ours == w.ours)
            .collect::<Vec<_>>();
        if hits.is_empty() {
            continue;
        }
        wave = Some(n);
        if let Some(issue) = combat::wave_issue(w) {
            note = format!("Wave {n} · {issue}");
            break;
        }
        let Some(r) = crate::combat_lab::analyze(w, cat, &hits) else {
            continue;
        };
        let Some(sim) = combat::example_fight(w, cat, r.best) else {
            continue;
        };
        let label = format!(
            "Wave {n} · closest trial {} · {} of {} opening pairs",
            r.best + 1,
            r.matched,
            hits.len()
        );
        if let Some((_, stats)) = crate::combat_lab::stat_difference(&sim, &hits) {
            note = format!("{label} · {stats}");
            break;
        }
        if let Some(h) = hits.get(r.matched) {
            let other = sim
                .events
                .iter()
                .filter(|e| e.kind == "Strike")
                .nth(r.matched)
                .map_or("end of attacks", |e| &e.detail);
            note = format!(
                "{label} · attack {} · recorded {} → {} · simulated {other}",
                r.matched + 1,
                h.attacker,
                h.defender
            );
            break;
        }
        note = format!("{label} · recorded pairs and stats matched");
    }
    Flag {
        game: game.into(),
        turn,
        wave,
        detail: format!("{summary} · {note}"),
    }
}

impl Review {
    fn check(&mut self, game: &str, turn: i32, kind: &str, odds: [i32; 3], result: usize) {
        if odds[result] == 0 {
            self.flags.push(Flag {
                game: game.to_owned(),
                wave: None,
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
                    r.calibration.observe(
                        game,
                        turn,
                        e.odds,
                        if result == 0 { "Win" } else { "Loss" },
                    );
                    let decisive = e.odds[0] + e.odds[2];
                    if decisive > 0 && e.odds[result] * 5 <= decisive {
                        let desc = format!(
                            "{} · {:.1}% chance among decisive trials",
                            if result == 0 { "Win" } else { "Loss" },
                            100.0 * f64::from(e.odds[result]) / f64::from(decisive)
                        );
                        r.diagnoses.push(diagnose(t, cat, game, turn, None, desc));
                    }
                    if e.odds[result] > 0 {
                        r.reproduced.push((turn, None));
                    }
                    r.check(game, turn, "Team result", e.odds, result);
                }
            }
            for (i, w) in t.waves.iter().enumerate() {
                r.waves += 1;
                let Some(estimate) = combat::captured_estimate(w, cat, 320) else {
                    let reason =
                        combat::wave_issue(w).unwrap_or_else(|| "Missing board".to_string());
                    *r.blockers.entry(reason).or_default() += 1;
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
                let prior = &t.waves[..i];
                let earlier = prior.iter().rev().take_while(|v| v.left.turn == turn);
                let number = 1 + earlier.clone().count();
                // If only one reserve remains, a stall replaces that side alone.
                // The same pairing change can also follow a conventional defeat.
                let ours_ready = !earlier.clone().any(|v| v.ours != w.ours);
                let enemy_ready = !earlier.clone().any(|v| v.right.hero != w.right.hero);
                if estimate.odds[outcome] == 0
                    && stall_explains(estimate.stalled, ours_ready, enemy_ready, outcome)
                {
                    r.stalemates += 1;
                    r.reproduced.push((turn, Some(number)));
                    continue;
                }
                if estimate.odds[outcome] > 0 {
                    r.reproduced.push((turn, Some(number)));
                } else {
                    let mut detail = format!(
                        "Wave {number} · {} vs {} · {} · simulated {}% win / {}% tie / {}% loss",
                        w.left.hero,
                        w.right.hero,
                        [
                            "opponent’s partner took over",
                            "both partners took over",
                            "our partner took over"
                        ][outcome],
                        estimate.odds[0],
                        estimate.odds[1],
                        estimate.odds[2]
                    );
                    if let Some(card) = later_card(t, w, number) {
                        detail.push_str(&format!(" · {card}"));
                    }
                    r.diagnoses.push(diagnose(
                        t,
                        cat,
                        game,
                        turn,
                        Some(number),
                        "Unmatched handoff".into(),
                    ));
                    r.flags.push(Flag {
                        game: game.clone(),
                        wave: Some(number),
                        turn,
                        detail,
                    });
                }
            }
        }
        r
    }
    pub(crate) fn merge(&mut self, mut other: Self) {
        self.games += other.games;
        self.waves += other.waves;
        self.simulated += other.simulated;
        self.transitions += other.transitions;
        self.stalemates += other.stalemates;
        self.teams += other.teams;
        self.checked += other.checked;
        for (k, n) in other.blockers {
            *self.blockers.entry(k).or_default() += n;
        }
        self.flags.append(&mut other.flags);
        self.diagnoses.append(&mut other.diagnoses);
        let a = &mut self.calibration;
        let b = other.calibration;
        a.rounds += b.rounds;
        a.wins += b.wins;
        a.expected += b.expected;
        a.squared_error += b.squared_error;
        a.surprises.extend(b.surprises);
        for (dst, src) in a.bins.iter_mut().zip(b.bins) {
            dst.0 += src.0;
            dst.1 += src.1;
        }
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
    fn single_reserve_handoffs_require_a_real_stalemate() {
        let side = |hero: &str, name: &str, attack, health| Seen {
            turn: 2,
            hero: hero.into(),
            board: vec![Card {
                name: name.into(),
                attack,
                health,
                ..Default::default()
            }],
            ..Default::default()
        };
        let saber = |hero| side(hero, "Manasaber", 4, 1);
        let cub = |hero| side(hero, "Cubling", 0, 1);
        let mut t = Tape {
            waves: vec![
                Wave {
                    ours: true,
                    left: saber("A"),
                    right: side("B", "Small", 0, 1),
                },
                Wave {
                    ours: true,
                    left: saber("A"),
                    right: saber("C"),
                },
                Wave {
                    ours: false,
                    left: side("D", "Camper", 2, 3),
                    right: cub("C"),
                },
            ],
            ..Default::default()
        };
        let review = |t: &Tape| Review::run(&[("game".into(), t.clone())], &Catalog::default());
        let result = review(&t);
        assert_eq!(
            (result.transitions, result.stalemates, result.flags.len()),
            (2, 1, 0)
        );
        for w in &mut t.waves {
            std::mem::swap(&mut w.left, &mut w.right);
            w.ours = w.left.hero == "B";
        }
        let result = review(&t);
        assert_eq!(
            (result.transitions, result.stalemates, result.flags.len()),
            (2, 1, 0)
        );
        // A mutual kill without surviving tokens is not a stalemate.
        let w = &mut t.waves[1];
        for c in [&mut w.left, &mut w.right] {
            c.board[0].name = "Plain".into();
        }
        let result = review(&t);
        assert_eq!((result.stalemates, result.flags.len()), (0, 1));
    }
    #[test]
    fn flagged_wave_identifies_later_cards_only_in_its_own_attack_log() {
        let side = |hero: &str, n| Seen {
            turn: 11,
            hero: hero.into(),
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
            left: side("A", 8),
            right: side("B", 1),
        });
        t.waves.push(Wave {
            ours: false,
            left: side("C", 5),
            right: side("B", 1),
        });
        for (wave, name) in [(2, "Other"), (1, "Wintergrasp Ghoul")] {
            t.attacks.push(crate::log::Attack {
                wave,
                turn: 11,
                ours: true,
                friendly: true,
                attacker: "You 1 · Body 8/8".into(),
                defender: format!("Enemy 3 · {name} 129/32 T S R"),
                ..Default::default()
            });
        }
        let r = Review::run(&[("game".into(), t)], &Catalog::default());
        assert_eq!(r.flags.len(), 1);
        assert_eq!(r.diagnoses.len(), 1);
        assert_eq!(r.diagnoses[0].wave, r.flags[0].wave);
        assert!(r.flags[0].detail.contains("Wintergrasp Ghoul"));
        assert!(!r.flags[0].detail.contains("Other"));
    }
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
