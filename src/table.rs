//! Where things sit on the game's table.
//!
//! The table keeps a 4:3 shape in the middle of the window, so every offset from
//! the centre follows the height. Offsets were measured at 1080p.

/// Centre of a row in thousandths of the window, and the space between cards.
pub type Row = [i32; 3];

pub const SHOP: usize = 0;
pub const BOARD: usize = 1;
pub const HAND: usize = 2;
/// Board markers sit under the cards. Their middle is this much higher.
const BOARD_LIFT: f64 = 0.14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spot {
    Card {
        zone: usize,
        slot: i32,
        count: usize,
    },
    Upgrade,
    Refresh,
    Freeze,
    Power,
    Bob,
    /// The countdown on the right edge of the table.
    Clock,
}

/// A game window with its aligned rows. All results are pixels from its corner.
#[derive(Clone, Copy, Debug)]
pub struct Table<'a> {
    pub w: f64,
    pub h: f64,
    pub rows: &'a [Row],
}
impl Table<'_> {
    /// Pixels per pixel of a 1080p game.
    pub fn scale(&self) -> f64 {
        self.h.min(self.w * 0.75) / 1080.
    }
    pub fn at(&self, spot: Spot) -> (f64, f64) {
        let k = self.scale();
        let from = |dx: f64, y: f64| (self.w / 2. + dx * k, self.h * y / 1080.);
        match spot {
            Spot::Card { zone, slot, count } => {
                let [cx, cy, space] = self.rows.get(zone).copied().unwrap_or([500, 500, 129]);
                let step = if zone == HAND {
                    // Cards in hand overlap once the hand fills up.
                    f64::from(space).min(520. / count.max(1) as f64)
                } else {
                    space as f64
                };
                let d = slot as f64 - (count as f64 + 1.) / 2.;
                let lift = if zone == BOARD { BOARD_LIFT } else { 0. };
                (
                    self.w * cx as f64 / 1000. + d * step * 1.08 * k,
                    self.h * (cy as f64 / 1000. - lift),
                )
            }
            Spot::Upgrade => from(-168., 206.),
            Spot::Refresh => from(168., 206.),
            Spot::Freeze => from(279., 180.),
            Spot::Power => from(176., 826.),
            Spot::Bob => from(2., 196.),
            Spot::Clock => from(592., 498.),
        }
    }
    /// Half the width and height of the ring that fits around it.
    pub fn reach(&self, spot: Spot) -> (f64, f64) {
        let k = self.scale();
        let (x, y) = match spot {
            Spot::Card { .. } => (66., 88.),
            Spot::Upgrade | Spot::Refresh => (60., 72.),
            Spot::Freeze => (53., 64.),
            Spot::Power => (74., 76.),
            Spot::Bob => (84., 96.),
            Spot::Clock => (78., 40.),
        };
        (x * k, y * k)
    }
    /// The card under a point, if the point is on one.
    pub fn card(&self, zone: usize, count: usize, at: (f64, f64)) -> Option<i32> {
        (1..=count as i32).find(|&slot| {
            let spot = Spot::Card { zone, slot, count };
            let (x, y) = self.at(spot);
            let (rx, ry) = self.reach(spot);
            ((at.0 - x) / rx).hypot((at.1 - y) / ry) <= 1.
        })
    }
}

/// Keep a panel at the same place on the game when its window moves or changes
/// size: as far from the nearer side, and from the top. Windows are given as
/// left, top, right and bottom; `widths` is the panel's before and after.
pub fn carry(at: [i32; 2], widths: [i32; 2], from: [i32; 4], to: [i32; 4], scale: f64) -> [i32; 2] {
    let grown = |v: i32| (f64::from(v) * scale).round() as i32;
    let right = at[0] + widths[0] / 2 > (from[0] + from[2]) / 2;
    [
        if right {
            to[2] - grown(from[2] - at[0] - widths[0]) - widths[1]
        } else {
            to[0] + grown(at[0] - from[0])
        },
        to[1] + grown(at[1] - from[1]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROWS: [Row; 3] = [[500, 367, 129], [500, 686, 129], [475, 895, 105]];
    fn table(w: f64, h: f64) -> Table<'static> {
        Table { w, h, rows: &ROWS }
    }
    #[test]
    fn rows_match_a_measured_1080p_table() {
        let t = table(1920., 1080.);
        // Measured card centres in pixels: the outer cards of a six-card shop
        // and of a full board.
        for (zone, slot, count, x, y) in [
            (SHOP, 1, 6, 612., 402.),
            (SHOP, 6, 6, 1306., 402.),
            (BOARD, 1, 7, 541., 590.),
            (BOARD, 7, 7, 1376., 590.),
        ] {
            let (a, b) = t.at(Spot::Card { zone, slot, count });
            assert!(
                (a - x).abs() < 9. && (b - y).abs() < 9.,
                "{a} {b} vs {x} {y}"
            );
        }
    }
    #[test]
    fn panels_follow_the_game_window() {
        let full = [0, 0, 2560, 1440];
        let window = [100, 50, 1080, 770];
        // One on the left and one on the right, each 20 pixels from its side.
        let left = carry([20, 100], [400, 200], full, window, 0.5);
        assert_eq!(left, [110, 100]);
        let right = carry([2140, 100], [400, 200], full, window, 0.5);
        assert_eq!(right, [1080 - 10 - 200, 100]);
        // And back again.
        assert_eq!(carry(left, [200, 400], window, full, 2.), [20, 100]);
        assert_eq!(carry(right, [200, 400], window, full, 2.), [2140, 100]);
        // To a second screen of the same size.
        let second = [2560, 0, 5120, 1440];
        assert_eq!(
            carry([2140, 100], [400, 400], full, second, 1.),
            [4700, 100]
        );
    }
    #[test]
    fn the_table_stays_centred_on_wide_and_tall_windows() {
        let wide = table(3440., 1440.);
        let k = 1440. / 1080.;
        assert_eq!(wide.at(Spot::Refresh).0, 1720. + 168. * k);
        let tall = table(1280., 1024.);
        assert!(tall.scale() < 1024. / 1080.);
        let (x, _) = tall.at(Spot::Clock);
        assert!(x < 1280.);
    }
    #[test]
    fn a_point_finds_its_card_and_misses_the_gaps() {
        let t = table(2560., 1440.);
        for count in 1..=7 {
            for slot in 1..=count as i32 {
                let at = t.at(Spot::Card {
                    zone: SHOP,
                    slot,
                    count,
                });
                assert_eq!(t.card(SHOP, count, at), Some(slot));
                assert_eq!(t.card(BOARD, count, at), None);
            }
        }
        assert_eq!(t.card(SHOP, 0, (1280., 528.)), None);
        assert_eq!(t.card(SHOP, 3, (10., 10.)), None);
    }
    #[test]
    fn a_full_hand_stays_narrower_than_the_table() {
        let t = table(1920., 1080.);
        let x = |slot| {
            t.at(Spot::Card {
                zone: HAND,
                slot,
                count: 10,
            })
            .0
        };
        assert!(x(10) - x(1) < 560.);
    }
}
