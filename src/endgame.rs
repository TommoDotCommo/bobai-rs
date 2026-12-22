//! Late Duos coaching uses complete openings only. Raw stats are a matchup cue.
use crate::{
    coach::Tape,
    log::Seen,
    model::{Card, State},
    view::View,
};
use serde::Serialize;

fn stats(board: &[Card]) -> i64 {
    board
        .iter()
        .map(|c| i64::from(c.attack.max(0)) + i64::from(c.health.max(0)))
        .sum()
}

fn behind(ours: i64, rivals: i64) -> bool {
    ours > 0 && rivals * 4 >= ours * 5
}

#[derive(Default, Clone, Serialize)]
pub struct Profile {
    #[serde(skip)]
    pub models: [crate::coach::Model; 2],
    pub habits: crate::decision::Habits,
    pub games: usize,
    pub losses: usize,
    pub wins: usize,
    pub complete: usize,
    pub review: Option<(usize, usize)>,
    pub pace: crate::insights::Pace,
    pub lesson: Option<crate::insights::Lesson>,
}
impl Profile {
    pub fn learn(records: &[(String, Tape)]) -> Self {
        let mut profile = Self {
            models: ["duos", "solo"].map(|m| crate::coach::Model::fit(records, m)),
            pace: crate::insights::Pace::learn(records),
            lesson: crate::insights::lesson(records),
            ..Default::default()
        };
        for (game, (_, t)) in records.iter().enumerate() {
            profile.habits.learn(t);
            let mut found = false;
            for (&turn, b) in t.teams.range(9..).rev() {
                if b.iter().any(|v| v.board.is_empty() || v.turn != turn) {
                    continue;
                }
                let Some(outcome) = t
                    .fights
                    .get(&turn)
                    .filter(|o| matches!(o.as_str(), "Win" | "Loss"))
                else {
                    continue;
                };
                profile.complete += 1;
                if !behind(
                    stats(&b[0].board) + stats(&b[1].board),
                    stats(&b[2].board) + stats(&b[3].board),
                ) {
                    continue;
                }
                found = true;
                if outcome == "Loss" {
                    profile.losses += 1;
                    if profile.review.is_none()
                        && let Some(i) = t
                            .steps
                            .iter()
                            .rposition(|s| s.state.turn == turn && s.state.phase == "recruit")
                    {
                        profile.review = Some((game, i));
                    }
                } else {
                    profile.wins += 1;
                }
            }
            profile.games += usize::from(found);
        }
        profile
    }
    pub fn summary(&self) -> String {
        format!(
            "{} wins / {} losses in {} games when rivals had at least 25% more attack + health",
            self.wins, self.losses, self.games
        )
    }
    pub fn coach(&self, s: &State, ally: &Seen, a: &Seen, b: &Seen) -> Option<String> {
        if s.mode != "duos"
            || s.phase != "recruit"
            || s.turn < 9
            || s.next <= 0
            || s.next_partner <= 0
            || s.next == s.next_partner
            || s.board.len() < 4
            || !s.choices.is_empty()
            || s.alternate
            || [ally, a, b]
                .iter()
                .any(|v| v.board.len() < 4 || !(1..=2).contains(&(s.turn - v.turn)))
        {
            return None;
        }
        let ours = stats(&s.board) + stats(&ally.board);
        let theirs = stats(&a.board) + stats(&b.board);
        if !behind(ours, theirs) {
            return None;
        }
        let mut line = format!(
            "Scouted team ~{}% ahead on stats.",
            (theirs - ours) * 100 / ours
        );
        if self.games >= 3 && self.losses > self.wins {
            line += &format!(
                " Lost {}/{} similar fights.",
                self.losses,
                self.losses + self.wins
            );
        }
        let shield = a.board.iter().chain(&b.board).any(|c| c.divine_shield);
        let answer = |c: &&Card| {
            c.minion() && (c.venomous || c.poisonous || c.name == "Leeroy the Reckless")
        };
        if let Some(c) = s.board.iter().find(answer) {
            line += &format!(" Protect {} for a large trade.", c.name);
        } else if let Some(c) = s.hand.iter().filter(|c| c.safe_to_play()).find(answer) {
            line += &format!(" Consider {} in hand.", c.name);
        } else if s.hand.len() < 10
            && let Some(c) = s
                .shop
                .iter()
                .filter(answer)
                .find(|c| (0..100).contains(&c.cost) && c.cost <= s.gold)
        {
            line += &format!(" Check {} in shop {}.", c.name, c.zone_position);
        } else {
            line += " Look for Venomous or Leeroy.";
        }
        if shield {
            line += " Break shields first.";
        }
        Some(line)
    }
    pub fn apply(&self, v: &mut View, s: &State, p: &crate::log::Parser) {
        // Repeat last game's takeaway once, before the first purchase matters.
        if s.turn <= 1
            && s.phase != "combat"
            && let Some(l) = &self.lesson
        {
            v.notes
                .push(("LESSON".into(), format!("Last game · {}", l.title)));
        }
        if let Some(line) = self.pace.warning(s) {
            v.notes.insert(0, ("DIP".into(), line));
        }
        if v.plan.first().is_some_and(|a| a.kind == "ROLL")
            && let Some(msg) = self.habits.hint(s)
        {
            v.advice.detail += &format!(" · {msg}");
        }
        if let (Some(ally), Some(a), Some(b)) = (
            &p.ally,
            p.scouted.get(&s.next),
            p.scouted.get(&s.next_partner),
        ) && let Some(line) = self.coach(s, ally, a, b)
        {
            v.notes.insert(0, ("LATE".into(), line));
        }
    }
}

/// Scale up to eight points for elimination and two for expected damage.
/// A damage cap below current health rules out elimination.
pub fn survival_penalty(s: &State, e: &crate::combat::Estimate) -> f64 {
    let hp = s.hp().max(1);
    let lethal = if s.damage_cap > 0 && s.damage_cap < hp {
        0
    } else {
        e.lethal
    };
    0.08 * f64::from(lethal) + 2. * (e.damage / f64::from(hp)).clamp(0., 1.)
}
