//! The game that just ended, told in one glance.
use crate::{
    history::Finish,
    insights::{self, Lesson},
    model::Catalog,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub turn: i32,
    /// Simulated win chance, when every effect in the fight is supported.
    pub win: Option<i32>,
    /// Empty for a tie.
    pub won: Option<bool>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Story {
    pub place: i32,
    pub field: i32,
    pub hero: String,
    pub build: String,
    pub turn: i32,
    pub beats: Vec<Beat>,
    /// What decided the game, from its results alone.
    pub turning: Option<String>,
    /// The turn it names.
    pub at: Option<i32>,
    pub lesson: Option<String>,
}
impl Story {
    pub fn tell(game: &Finish, lesson: Option<&Lesson>, cat: &Catalog) -> Self {
        let beats = insights::odds_curve(&game.tape, cat)
            .into_iter()
            .map(|f| Beat {
                turn: f.turn,
                win: f.odds.map(|o| o[0]),
                won: match f.result.as_str() {
                    "Win" => Some(true),
                    "Loss" => Some(false),
                    _ => None,
                },
            })
            .collect::<Vec<_>>();
        let (at, turning) = turning(&beats, game.place).unzip();
        Self {
            place: game.place,
            field: if game.mode == "duos" { 4 } else { 8 },
            hero: game.hero.clone(),
            build: game.build.clone(),
            turn: game.turn,
            turning,
            at,
            lesson: lesson.map(|l| l.title.clone()),
            beats,
        }
    }
    pub fn headline(&self) -> String {
        let suffix = match self.place {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        };
        format!("{}{suffix}", self.place)
    }
    /// The better half of the lobby.
    pub fn good(&self) -> bool {
        self.place > 0 && self.place * 2 <= self.field
    }
}
fn tally(beats: &[Beat]) -> (usize, usize) {
    (
        beats.iter().filter(|b| b.won == Some(true)).count(),
        beats.iter().filter(|b| b.won.is_some()).count(),
    )
}
/// The turn that decided the game and one sentence about it.
fn turning(beats: &[Beat], place: i32) -> Option<(i32, String)> {
    // A lost fight that the boards said you should win outweighs any trend.
    let upset = beats
        .iter()
        .filter(|b| b.won == Some(false))
        .filter_map(|b| Some((b.win.filter(|w| *w >= 70)?, b.turn)))
        .max();
    let last = beats.iter().rev().find(|b| b.won.is_some())?.turn;
    if let Some((win, _)) = upset.filter(|(_, turn)| place > 1 && *turn == last) {
        return Some((last, format!("You lost the last fight at {win}% to win")));
    }
    let rate = |(won, all): (usize, usize)| won as f64 / all.max(1) as f64;
    let split = (2..beats.len().saturating_sub(1))
        .filter_map(|i| {
            let (a, b) = (tally(&beats[..i]), tally(&beats[i..]));
            (a.1 >= 2 && b.1 >= 2).then(|| (rate(b) - rate(a), i, a, b))
        })
        .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))?;
    let (change, i, before, after) = split;
    let turn = beats[i].turn;
    if change <= -0.4 {
        let text = format!(
            "It turned on turn {turn}: {} of {} won before, {} of {} after",
            before.0, before.1, after.0, after.1
        );
        Some((turn, text))
    } else if change >= 0.4 {
        let text = format!(
            "You took over on turn {turn}: {} of {} won from there",
            after.0, after.1
        );
        Some((turn, text))
    } else {
        upset.map(|(win, turn)| {
            let text = format!("Bad luck on turn {turn}: lost at {win}% to win");
            (turn, text)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn beats(results: &str, win: Option<i32>) -> Vec<Beat> {
        results
            .chars()
            .enumerate()
            .map(|(i, c)| Beat {
                turn: i as i32 + 1,
                win,
                won: match c {
                    'W' => Some(true),
                    'L' => Some(false),
                    _ => None,
                },
            })
            .collect()
    }
    #[test]
    fn the_break_in_results_is_the_turning_point() {
        let t = turning(&beats("WWWWWLLL", Some(50)), 5).unwrap();
        let text = "It turned on turn 6: 5 of 5 won before, 0 of 3 after";
        assert_eq!(t, (6, text.into()));
        let t = turning(&beats("LLLWWWWW", None), 1).unwrap();
        assert!(t.1.starts_with("You took over on turn 4"));
        assert_eq!(turning(&beats("WLWLWLWL", None), 4), None);
        assert_eq!(turning(&[], 4), None);
        assert_eq!(turning(&beats("TT", None), 4), None);
    }
    #[test]
    fn a_favoured_last_fight_that_was_lost_comes_first() {
        let mut b = beats("WWWWWLLL", Some(40));
        b[7].win = Some(81);
        assert!(turning(&b, 2).unwrap().1.contains("81%"));
        // The winner of the game did not lose it on bad luck.
        assert!(!turning(&b, 1).unwrap().1.contains("81%"));
    }
    #[test]
    fn a_story_knows_the_better_half_of_each_mode() {
        let game = |mode: &str, place| Finish {
            mode: mode.into(),
            place,
            ..Default::default()
        };
        let cat = Catalog::default();
        let tell = |mode, place| Story::tell(&game(mode, place), None, &cat);
        assert!(tell("duos", 2).good() && !tell("duos", 3).good());
        assert!(tell("solo", 4).good() && !tell("solo", 5).good());
        assert_eq!(tell("solo", 3).headline(), "3rd");
    }
}
