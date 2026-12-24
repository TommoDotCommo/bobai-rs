//! What matters right now: how much of the turn is left, whether the player is
//! hesitating, and what would be lost by letting the shop close.
use crate::{ink::Glyph, model::*, planner::Action};

const DAY: f64 = 86_400.;
/// Shop time the log's limit still includes once a Timewarp visit has ended.
const VISIT: f64 = 30.;
/// The limit predicts the end of a turn within about ten seconds either way.
/// Speak up early enough to act on it when the turn ends at the short side.
const CLOSING: f64 = 26.;

/// The shop's clock, in seconds since midnight as the game log writes them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    /// When the player could see the shop. Zero while there is no shop.
    opened: f64,
    limit: f64,
    acted: f64,
    visit: Visit,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Visit {
    #[default]
    None,
    Here,
    Over,
}
/// The time of day at the start of a log line, such as `D 20:12:36.9423969`.
pub fn stamp(line: &str) -> Option<f64> {
    let mut parts = line.get(2..18)?.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600. + m * 60. + s)
}
/// Seconds from one time of day to a later one, across midnight if needed.
pub(crate) fn since(from: f64, now: f64) -> f64 {
    (now - from + DAY / 2.).rem_euclid(DAY) - DAY / 2.
}
impl Clock {
    pub(crate) fn open(&mut self, at: f64, limit: i32) {
        let visited = self.visit == Visit::Over;
        *self = Self {
            opened: at,
            limit: f64::from(limit) - if visited { VISIT } else { 0. },
            acted: at,
            visit: self.visit,
        };
    }
    /// The log ends a visit just before it opens the normal shop.
    pub(crate) fn visit(&mut self, started: bool) {
        self.visit = if started { Visit::Here } else { Visit::Over };
    }
    /// A shop that stays open for this many more seconds.
    pub fn preview(now: f64, left: f64) -> Self {
        Self {
            opened: now - 60.,
            limit: 60. + left,
            acted: now,
            visit: Visit::None,
        }
    }
    pub(crate) fn act(&mut self, at: f64) {
        self.acted = at;
    }
    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }
    /// Roughly how long the shop stays open. The log has no exact end.
    pub fn left(&self, now: f64) -> Option<f64> {
        (self.opened > 0. && self.limit > 0. && self.visit != Visit::Here)
            .then(|| self.limit - since(self.opened, now))
    }
    /// The turn is about to end. A stale clock says nothing.
    pub fn closing(&self, now: f64) -> bool {
        self.left(now)
            .is_some_and(|t| (-20. ..CLOSING).contains(&t))
    }
    /// Seconds since the player last did something in this shop.
    pub fn idle(&self, now: f64) -> f64 {
        if self.opened > 0. {
            since(self.acted, now).max(0.)
        } else {
            0.
        }
    }
}

/// When MechaBob shows the next move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Assist {
    /// As soon as it knows.
    #[default]
    Always,
    /// Only after the player has stopped to think.
    Pause,
    /// Only when the shop is about to close with something left to do.
    Late,
}
impl Assist {
    pub const ALL: [Self; 3] = [Self::Always, Self::Pause, Self::Late];
    pub const PAUSE: f64 = 4.;
    pub fn title(self) -> &'static str {
        match self {
            Self::Always => "Right away",
            Self::Pause => "When I pause",
            Self::Late => "Last call only",
        }
    }
    pub fn detail(self) -> &'static str {
        match self {
            Self::Always => "The next move is on the table as soon as MechaBob knows it.",
            Self::Pause => "Play on and MechaBob stays quiet. Stop for four seconds and it helps.",
            Self::Late => "You play alone. MechaBob speaks up only when time is running out.",
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    /// Whether to show the next move now. Without a running shop clock, as in
    /// hero selection, there is no pause to wait for.
    pub fn speaks(self, clock: &Clock, now: f64) -> bool {
        if clock.opened <= 0. {
            return true;
        }
        match self {
            Self::Always => true,
            Self::Pause => clock.idle(now) >= Self::PAUSE || clock.closing(now),
            Self::Late => clock.closing(now),
        }
    }
}

/// Something still worth doing before the shop closes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loose {
    pub glyph: Glyph,
    pub text: String,
}
/// What the current plan would lose if the shop closed now, most urgent first.
/// Empty means the turn is finished.
pub fn loose_ends(s: &State, plan: &[Action]) -> Vec<Loose> {
    if !s.choices.is_empty() || s.phase == "pick" {
        return vec![Loose {
            glyph: Glyph::Eye,
            text: "Pick a card".into(),
        }];
    }
    let mut out: Vec<(Glyph, usize)> = vec![];
    let mut add = |glyph| match out.iter_mut().find(|(g, _)| *g == glyph) {
        Some((_, n)) => *n += 1,
        None => out.push((glyph, 1)),
    };
    for (i, a) in plan.iter().enumerate() {
        if crate::cues::implied(plan, i) {
            continue;
        }
        match a.kind {
            "PLAY" => add(Glyph::Hand),
            "BUY" => add(Glyph::Coin),
            "LEVEL" => add(Glyph::Up),
            "POWER" | "ACTIVATE" => add(Glyph::Bolt),
            "FREEZE" => add(Glyph::Snow),
            // Later refreshes are only an idea. The first one is unspent gold.
            "ROLL" if i == 0 => add(Glyph::Refresh),
            "PASS" => add(Glyph::Swap),
            _ => {}
        }
    }
    out.truncate(3);
    out.into_iter()
        .map(|(glyph, n)| Loose {
            glyph,
            text: match glyph {
                Glyph::Hand => format!("Play {n}"),
                Glyph::Coin if n == 1 => "Buy".into(),
                Glyph::Coin => format!("Buy {n}"),
                Glyph::Up => "Level".into(),
                Glyph::Bolt => "Power".into(),
                Glyph::Snow => "Freeze".into(),
                Glyph::Refresh if s.free_refreshes > 0 => "Free refresh".into(),
                Glyph::Refresh => format!("{} gold", s.gold),
                _ => "Pass".into(),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn step(kind: &'static str) -> Action {
        Action {
            kind,
            ..Default::default()
        }
    }
    #[test]
    fn log_times_become_seconds() {
        let at = stamp("D 20:12:36.9423969 GameState.SendOption() - x").unwrap();
        assert!((at - 72756.94).abs() < 0.01);
        assert_eq!(stamp("D 20:12"), None);
        assert_eq!(stamp("D aa:bb:cc.0000000 x"), None);
    }
    #[test]
    fn the_clock_counts_down_and_crosses_midnight() {
        let mut c = Clock::default();
        assert_eq!(c.left(100.), None);
        assert!(!c.closing(100.));
        c.open(DAY - 10., 40);
        assert_eq!(c.left(5.), Some(25.));
        assert!(c.closing(5.) && !c.closing(DAY - 9.));
        assert_eq!(c.idle(5.), 15.);
        c.act(2.);
        assert_eq!(c.idle(5.), 3.);
        // Long after the turn the clock is stale, not urgent.
        assert!(!c.closing(3000.));
        c.close();
        assert_eq!(c.left(5.), None);
        assert_eq!(c.idle(5.), 0.);
    }
    #[test]
    fn a_timewarp_visit_uses_up_part_of_the_turn() {
        let mut c = Clock::default();
        c.visit(true);
        assert_eq!(c.left(1050.), None);
        c.visit(false);
        c.open(1060., 110);
        assert_eq!(c.left(1060.), Some(80.));
        // The next turn starts fresh.
        c.close();
        c.open(1200., 90);
        assert_eq!(c.left(1200.), Some(90.));
    }
    #[test]
    fn help_waits_for_the_chosen_moment() {
        let mut c = Clock::default();
        c.open(1000., 60);
        assert!(Assist::Always.speaks(&c, 1001.));
        assert!(!Assist::Pause.speaks(&c, 1003.));
        assert!(Assist::Pause.speaks(&c, 1004.));
        c.act(1005.);
        assert!(!Assist::Pause.speaks(&c, 1008.));
        assert!(!Assist::Late.speaks(&c, 1020.));
        assert!(Assist::Late.speaks(&c, 1040.));
        assert_eq!(Assist::Late.next(), Assist::Always);
    }
    #[test]
    fn loose_ends_count_and_merge() {
        let s = State {
            phase: "recruit".into(),
            gold: 4,
            ..Default::default()
        };
        let list = |plan: &[&'static str]| {
            let plan: Vec<_> = plan.iter().map(|k| step(k)).collect();
            loose_ends(&s, &plan)
                .into_iter()
                .map(|l| l.text)
                .collect::<Vec<_>>()
        };
        assert_eq!(list(&["PLAY", "BUY", "PLAY"]), ["Play 2", "Buy"]);
        assert_eq!(list(&["ROLL"]), ["4 gold"]);
        assert_eq!(list(&["BUY", "ROLL"]), ["Buy"]);
        assert!(list(&["END_TURN"]).is_empty());
        let pick = State {
            phase: "pick".into(),
            ..Default::default()
        };
        assert_eq!(loose_ends(&pick, &[])[0].text, "Pick a card");
    }
}
