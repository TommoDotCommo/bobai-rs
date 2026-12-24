//! Descriptive combat outcomes. A grade never depends on agreeing with MechaBob.
use crate::coach::Tape;
use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Phase {
    pub label: &'static str,
    pub wins: usize,
    pub losses: usize,
    pub earlier: usize,
    pub baseline: Option<f64>,
    pub first_loss: Option<usize>,
}
impl Phase {
    pub fn rate(&self) -> Option<f64> {
        let n = self.wins + self.losses;
        (n > 0).then(|| 100. * self.wins as f64 / n as f64)
    }
    pub fn summary(&self) -> String {
        let fights = self.wins + self.losses;
        let mut s = format!("{}: won {} of {fights} fights", self.label, self.wins);
        if let (Some(p), Some(b)) = (self.rate(), self.baseline) {
            s += &format!(
                ", {p:.0}%. In {} earlier games you won {b:.0}%.",
                self.earlier
            );
        }
        s
    }
}
#[derive(Serialize)]
pub struct Scorecard {
    pub grade: &'static str,
    pub wins: usize,
    pub losses: usize,
    pub unknown: usize,
    pub phases: Vec<Phase>,
    pub focus: Option<usize>,
}
impl Scorecard {
    pub fn heading(&self) -> String {
        format!(
            "Combat grade {}: {} wins, {} losses, {} not scored",
            self.grade, self.wins, self.losses, self.unknown
        )
    }
}
fn mode(t: &Tape) -> Option<&str> {
    t.steps
        .iter()
        .map(|x| x.state.mode.as_str())
        .find(|m| matches!(*m, "solo" | "duos"))
}
impl Tape {
    pub fn scorecard(&self, earlier: &[(String, Tape)]) -> Scorecard {
        let current = mode(self);
        let mut wins = 0;
        let mut losses = 0;
        let mut phases = vec![];
        let mut focus = None;
        let mut gap = 0.;
        for (lo, hi, label) in [
            (1, 4, "Turns 1–4"),
            (5, 8, "Turns 5–8"),
            (9, i32::MAX, "Turn 9 and later"),
        ] {
            let mut phase = Phase {
                label,
                ..Default::default()
            };
            let mut turns = vec![];
            for (&turn, result) in self.fights.range(lo..=hi) {
                match result.as_str() {
                    "Win" => phase.wins += 1,
                    "Loss" => {
                        phase.losses += 1;
                        if phase.first_loss.is_none() {
                            phase.first_loss = self
                                .steps
                                .iter()
                                .rposition(|s| s.state.turn == turn && s.state.phase == "recruit");
                        }
                    }
                    _ => continue,
                }
                turns.push(turn);
            }
            if turns.is_empty() {
                continue;
            }
            wins += phase.wins;
            losses += phase.losses;
            if current.is_some() && turns.len() >= 2 {
                let mut sum = 0.;
                for (_, t) in earlier.iter().filter(|(_, t)| mode(t) == current) {
                    let (mut w, mut n) = (0, 0);
                    for turn in &turns {
                        match t.fights.get(turn).map(String::as_str) {
                            Some("Win") => {
                                w += 1;
                                n += 1;
                            }
                            Some("Loss") => n += 1,
                            _ => {}
                        }
                    }
                    if n >= 2 {
                        sum += 100. * w as f64 / n as f64;
                        phase.earlier += 1;
                    }
                }
                if phase.earlier >= 3 {
                    let base = sum / phase.earlier as f64;
                    phase.baseline = Some(base);
                    let diff = base - phase.rate().unwrap();
                    if diff > gap && phase.first_loss.is_some() {
                        focus = Some(phases.len());
                        gap = diff;
                    }
                }
            }
            phases.push(phase);
        }
        let n = wins + losses;
        let grade = if n < 5 {
            "pending"
        } else if wins * 100 >= 75 * n {
            "A"
        } else if wins * 100 >= 60 * n {
            "B"
        } else if wins * 100 >= 45 * n {
            "C"
        } else {
            "D"
        };
        Scorecard {
            grade,
            wins,
            losses,
            unknown: self.fights.len() - n,
            phases,
            focus,
        }
    }
}
