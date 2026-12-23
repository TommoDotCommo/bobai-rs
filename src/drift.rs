//! What a scouted board has probably become since it was seen.
//!
//! In Duos the three other teams take turns, so the last look at the next one is
//! usually three turns old. Boards grow about fivefold in that time. The public
//! averages tell how much boards grow between two turns, but a single board can
//! stray far from that. Every simulated fight therefore draws its own size.
use crate::{log::Seen, model::Catalog};
use rand::{Rng, rngs::StdRng};

/// How far a board strays from the average growth in one turn, as the standard
/// deviation of the logarithm. In 13 recorded Duos games it was 0.37 after one
/// turn, 0.52 after two and 0.6 to 0.7 after three, much like a random walk.
const STRAY: f64 = 0.4;
/// Extra strength of a rival per turn, on top of Attack and Health. An old board
/// lacks the shields, Reborn and synergies gained since: three turns later rivals
/// had 0.9 Divine Shields instead of 0.3. Without this the forecast was 16 points
/// too hopeful. Leaving out any one of the 13 games led to the same value.
const GAINED: f64 = 1.1;
/// Older boards say too little about the next fight.
pub const OLDEST: i32 = 4;
/// Keeps later buffs of a huge board within range.
const LARGEST: f64 = 1e8;

/// Growth of a board between the turn it was seen and now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drift {
    mean: f64,
    spread: f64,
    /// What fights feel beyond the size, see `GAINED`.
    edge: f64,
}
impl Drift {
    /// For players who are out or no longer play.
    pub const STOPPED: Self = Self {
        mean: 1.,
        spread: 0.,
        edge: 1.,
    };
    /// None without public averages for both turns.
    pub fn between(cat: &Catalog, mode: &str, from: i32, to: i32) -> Option<Self> {
        let average = |turn| {
            let n = *cat.averages.get(&(mode.to_owned(), turn))?;
            (n > 0).then_some(f64::from(n))
        };
        (to > from).then_some(())?;
        Some(Self {
            mean: (average(to)? / average(from)?).max(1.),
            spread: STRAY * f64::from(to - from).sqrt(),
            edge: 1.,
        })
    }
    /// The same for a rival.
    pub fn against(self, turns: i32) -> Self {
        Self {
            edge: GAINED.powi(turns),
            ..self
        }
    }
    /// The public average is a mean, which a few giant boards pull up. The middle
    /// of the draws lies below it, so that their mean comes out right.
    pub fn typical(self) -> f64 {
        (self.mean * (-self.spread.powi(2) / 2.).exp()).max(1.)
    }
    /// Boards hardly ever shrink: 3 of 117 did from one turn to the next.
    fn draw(self, rng: &mut StdRng) -> f64 {
        let (a, b): (f64, f64) = (1. - rng.r#gen::<f64>(), rng.r#gen());
        let normal = (-2. * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos();
        (self.mean * (self.spread * normal - self.spread.powi(2) / 2.).exp()).max(1.)
    }
    /// One possible size, as a change to apply to Attack and Health.
    pub(crate) fn scale(self, rng: &mut StdRng) -> impl Fn(i32) -> i32 {
        let by = self.draw(rng) * self.edge;
        move |n| (f64::from(n) * by).round().min(LARGEST.max(f64::from(n))) as i32
    }
}
/// Two looks at exactly the same board: the player has left or is out.
pub(crate) fn stopped(before: &Seen, now: &Seen) -> bool {
    before.turn < now.turn
        && !now.board.is_empty()
        && before.board.len() == now.board.len()
        && before
            .board
            .iter()
            .zip(&now.board)
            .all(|(a, b)| a.card_id == b.card_id && a.attack == b.attack && a.health == b.health)
}
impl Seen {
    /// Fit for a forecast: seen in the last two turns, or older with a known growth.
    pub fn usable(&self, turn: i32) -> bool {
        let limit = if self.drift.is_some() { OLDEST } else { 2 };
        (1..=limit).contains(&(turn - self.turn))
    }
    /// The size it has probably reached, as Attack plus Health. Nothing for a
    /// board that has hardly changed.
    pub fn likely(&self) -> Option<i64> {
        let by = self.drift?.typical();
        (by >= 1.25).then(|| (crate::pace::stats(&self.board) as f64 * by).round() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Card;
    use rand::SeedableRng;
    fn cat() -> Catalog {
        let mut cat = Catalog::default();
        for (turn, stats) in [(7, 100), (8, 200), (10, 1000), (18, 90)] {
            cat.averages.insert(("duos".into(), turn), stats);
        }
        cat
    }
    #[test]
    fn growth_follows_the_public_averages_and_widens_with_age() {
        let cat = cat();
        let one = Drift::between(&cat, "duos", 7, 8).unwrap();
        let three = Drift::between(&cat, "duos", 7, 10).unwrap();
        assert_eq!((one.mean, three.mean), (2., 10.));
        assert!(three.spread > one.spread);
        assert!(three.typical() < 10. && three.typical() > 7.);
        // No average for one of the turns, another mode, or no time in between.
        assert!(Drift::between(&cat, "duos", 6, 10).is_none());
        assert!(Drift::between(&cat, "solo", 7, 10).is_none());
        assert!(Drift::between(&cat, "duos", 8, 8).is_none());
        // Late averages fall because the giants have already won.
        assert_eq!(Drift::between(&cat, "duos", 10, 18).unwrap().mean, 1.);
    }
    #[test]
    fn draws_average_out_to_the_growth_and_never_shrink_a_board() {
        let d = Drift::between(&cat(), "duos", 7, 10).unwrap();
        let mut rng = StdRng::seed_from_u64(5);
        let mut all: Vec<f64> = (0..20_000).map(|_| d.draw(&mut rng)).collect();
        let mean = all.iter().sum::<f64>() / all.len() as f64;
        assert!((mean - 10.).abs() < 0.4, "{mean}");
        all.sort_by(f64::total_cmp);
        assert!((all[10_000] - d.typical()).abs() < 0.3);
        assert!(all[0] >= 1.);
        // A rival fights harder, but the board is not shown as any bigger.
        let rival = d.against(3);
        assert_eq!(rival.typical(), d.typical());
        let hit = |d: Drift| d.scale(&mut StdRng::seed_from_u64(1))(10_000);
        assert!((f64::from(hit(rival)) / f64::from(hit(d)) - 1.331).abs() < 0.01);
        let same = Drift::STOPPED.scale(&mut rng);
        assert_eq!([0, 7, i32::MAX].map(same), [0, 7, i32::MAX]);
    }
    #[test]
    fn an_unchanged_board_means_nobody_plays_it() {
        let seen = |turn, attack| Seen {
            turn,
            board: vec![Card {
                card_id: "A".into(),
                attack,
                health: 3,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(stopped(&seen(5, 2), &seen(8, 2)));
        assert!(!stopped(&seen(5, 2), &seen(8, 4)));
        assert!(!stopped(&seen(8, 2), &seen(8, 2)));
        assert!(!stopped(&Seen::default(), &seen(8, 2)));
    }
    #[test]
    fn an_old_board_is_only_usable_with_a_growth() {
        let mut b = Seen {
            turn: 7,
            ..Default::default()
        };
        assert_eq!(
            [7, 8, 9, 10, 11].map(|t| b.usable(t)),
            [false, true, true, false, false]
        );
        b.drift = Some(Drift::STOPPED);
        assert_eq!(
            [7, 8, 10, 11, 12].map(|t| b.usable(t)),
            [false, true, true, true, false]
        );
    }
}
