//! How a board compares with the average one at the same point of the game.
use crate::model::{Card, Catalog, State, list, num};
use serde_json::Value;
use std::{collections::BTreeMap, ops::RangeInclusive};

/// Turns with a line in the advisor. Earlier boards are all alike. Later, hardly anyone reaches the average, because
/// a few giant boards carry it.
const TURNS: RangeInclusive<i32> = 4..=12;
/// Right after a patch the feed starts over.
const GAMES: f64 = 1000.;

/// From turn eight the middle board has about two thirds of the average, so being
/// a little below it is normal and not worth a warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Ahead,
    Usual,
    Behind,
}
impl Standing {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ahead => "Ahead",
            Self::Usual => "Usual size",
            Self::Behind => "Behind",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub turn: i32,
    /// Attack plus Health of the player's whole board.
    pub stats: i64,
    /// The same for an average player going into this turn's fight.
    pub average: i32,
}
/// One number for each turn. The feed lists boards by hero, so weigh them by games.
pub fn averages(heroes: &Value) -> BTreeMap<i32, i32> {
    let mut turns = BTreeMap::<i32, (f64, f64)>::new();
    for hero in list(heroes) {
        let games = f64::from(num(&hero["dataPoints"]).max(0));
        for row in list(&hero["warbandStats"]) {
            if let Some(stats) = row["averageStats"].as_f64().filter(|n| *n > 0.) {
                let all = turns.entry(num(&row["turn"])).or_default();
                all.0 += stats * games;
                all.1 += games;
            }
        }
    }
    turns
        .into_iter()
        .filter(|(_, (_, games))| *games >= GAMES)
        .map(|(turn, (stats, games))| (turn, (stats / games).round() as i32))
        .collect()
}
/// Players per turn behind an average Tier.
const PLAYERS: i32 = 100;
/// An upgrade is normal once about this share of good players has made it.
const SHARE: f64 = 0.25;
/// Health and Armor at which the next fight matters more than the next Tier.
const LOW: i32 = 15;

/// Average Tavern Tier for each turn of one curve in the feed.
pub fn tiers(curve: &Value) -> BTreeMap<i32, f64> {
    list(curve)
        .filter(|row| num(&row["games"]) >= PLAYERS)
        .filter_map(|row| Some((num(&row["t"]), row["tier"].as_f64()?)))
        .filter(|(turn, tier)| *turn > 0 && (1.0..=7.0).contains(tier))
        .collect()
}
/// The Tier players who finish well have on average by this turn.
pub fn usual_tier(turn: i32, cat: &Catalog) -> Option<f64> {
    // Long games are rare, and the pace is flat by then.
    let last = || {
        let (last, tier) = cat.tiers.last_key_value()?;
        (turn > *last).then_some(tier)
    };
    cat.tiers.get(&turn).or_else(last).copied()
}
/// Tiers behind that pace, or zero.
///
/// This says when an upgrade is common, not that it wins. Someone about to die
/// has other worries, so there it is zero too.
pub fn behind(turn: i32, tier: i32, hp: i32, cat: &Catalog) -> f64 {
    if hp <= LOW {
        return 0.;
    }
    usual_tier(turn, cat).map_or(0., |usual| (usual - f64::from(tier)).max(0.))
}
pub fn tiers_behind(s: &State, cat: &Catalog) -> f64 {
    if s.damage_cap > 0 && s.hp() <= s.damage_cap {
        return 0.;
    }
    behind(s.turn, s.tavern_tier, s.hp(), cat)
}
/// Do players who finish well often have the next Tier by now?
pub fn upgrade_is_normal(s: &State, cat: &Catalog) -> bool {
    tiers_behind(s, cat) >= SHARE
}
pub fn stats(board: &[Card]) -> i64 {
    board
        .iter()
        .map(|c| i64::from(c.attack.max(0)) + i64::from(c.health.max(0)))
        .sum()
}
impl Pace {
    /// None without a public average for this mode and turn.
    pub fn new(s: &State, cat: &Catalog) -> Option<Self> {
        TURNS.contains(&s.turn).then_some(())?;
        let average = *cat.averages.get(&(s.mode.clone(), s.turn))?;
        (!s.alternate).then(|| Self {
            turn: s.turn,
            stats: stats(&s.board),
            average,
        })
    }
    /// Only fair once the turn is spent. Boards nearly double in a late turn.
    pub fn standing(&self) -> Standing {
        let average = i64::from(self.average);
        if self.stats >= average {
            Standing::Ahead
        } else if self.stats * 2 >= average {
            Standing::Usual
        } else {
            Standing::Behind
        }
    }
    /// How far a meter is filled, in percent. The average sits in the middle.
    pub fn fill(&self) -> i32 {
        (self.stats * 50 / i64::from(self.average.max(1))).clamp(0, 100) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn feed() -> Value {
        json!([
            {"dataPoints": 3000, "warbandStats": [
                {"turn": 3, "averageStats": 15.0},
                {"turn": 8, "averageStats": 200.0},
                {"turn": 9, "averageStats": null},
                {"turn": 13, "averageStats": 4000.0}]},
            {"dataPoints": 1000, "warbandStats": [
                {"turn": 8, "averageStats": 300.0},
                {"turn": 9, "averageStats": 480.0}]},
            {"dataPoints": null, "warbandStats": [{"turn": 8, "averageStats": 9000.0}]},
            {"dataPoints": 900, "warbandStats": [{"turn": 10, "averageStats": 950.0}]}
        ])
    }
    #[test]
    fn heroes_count_by_their_games_and_thin_turns_are_left_out() {
        assert_eq!(
            averages(&feed()),
            BTreeMap::from([(3, 15), (8, 225), (9, 480), (13, 4000)])
        );
        assert!(averages(&Value::Null).is_empty());
    }
    #[test]
    fn a_board_is_measured_whole_and_only_where_an_average_exists() {
        let mut cat = Catalog::default();
        cat.averages.insert(("duos".into(), 8), 225);
        let minion = |attack, health| Card {
            attack,
            health,
            ..Default::default()
        };
        let mut s = State {
            mode: "duos".into(),
            turn: 8,
            board: vec![minion(100, 120), minion(0, 90)],
            ..Default::default()
        };
        let pace = Pace::new(&s, &cat).unwrap();
        assert_eq!((pace.turn, pace.stats, pace.average), (8, 310, 225));
        s.alternate = true;
        assert!(Pace::new(&s, &cat).is_none());
        s.alternate = false;
        s.mode = "solo".into();
        assert!(Pace::new(&s, &cat).is_none());
    }
    #[test]
    fn upgrades_are_normal_once_enough_good_players_made_them() {
        let curve = json!([
            {"t": 4, "games": 287, "tier": 2.48},
            {"t": 5, "games": 287, "tier": 3.03},
            {"t": 11, "games": 200, "tier": 5.32},
            {"t": 17, "games": 40, "tier": 6.0}
        ]);
        let mut cat = Catalog::default();
        let at = |turn, tavern_tier, health| State {
            turn,
            tavern_tier,
            health,
            ..Default::default()
        };
        assert!(!upgrade_is_normal(&at(4, 2, 30), &cat));
        cat.tiers = tiers(&curve);
        assert_eq!(cat.tiers.len(), 3);
        assert!(upgrade_is_normal(&at(4, 2, 30), &cat));
        assert!(!upgrade_is_normal(&at(4, 3, 30), &cat));
        assert!(!upgrade_is_normal(&at(5, 3, 30), &cat));
        // Behind the pace is a reason to catch up.
        assert!(upgrade_is_normal(&at(5, 1, 30), &cat));
        assert!(upgrade_is_normal(&at(14, 5, 30), &cat));
        assert!(!upgrade_is_normal(&at(14, 6, 30), &cat));
        assert!(!upgrade_is_normal(&at(4, 2, 12), &cat));
        assert!(!upgrade_is_normal(&at(7, 2, 30), &cat));
        assert!((tiers_behind(&at(4, 2, 30), &cat) - 0.48).abs() < 1e-9);
        assert_eq!(tiers_behind(&at(4, 3, 30), &cat), 0.);
        assert_eq!(tiers_behind(&at(4, 2, 12), &cat), 0.);
    }
    #[test]
    fn a_little_below_the_average_is_usual() {
        let at = |stats| Pace {
            turn: 8,
            stats,
            average: 222,
        };
        assert_eq!(at(222).standing(), Standing::Ahead);
        assert_eq!(at(150).standing(), Standing::Usual);
        assert_eq!(at(110).standing(), Standing::Behind);
        assert_eq!([0, 111, 222, 9000].map(|n| at(n).fill()), [0, 25, 50, 100]);
    }
}
