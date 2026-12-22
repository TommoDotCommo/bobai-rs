//! Marks for the next move as small pictures, each in its own place on the table.
//!
//! One loud mark is what to do now. Everything after it is a thin numbered ring.
use crate::{
    cues::{Cue, Mark, Tone},
    ink::{self, Glyph, Ink},
    table::{BOARD, SHOP, Spot, Table},
};

/// A picture and the place of its top-left corner, in pixels of the game window.
pub struct Decal {
    pub left: i32,
    pub top: i32,
    pub ink: Ink,
}
/// Straight RGBA pixels with their width and height.
pub type Picture<'a> = (&'a [u8], usize, usize);

pub fn color(tone: Tone) -> u32 {
    match tone {
        Tone::Go => ink::GO,
        Tone::Lose => ink::LOSE,
        Tone::Touch => ink::TOUCH,
        Tone::Rare => ink::RARE,
    }
}
type Point = (f32, f32);
fn point(p: (f64, f64)) -> Point {
    (p.0 as f32, p.1 as f32)
}
/// An empty decal that covers a box, and that box's corner.
fn sheet(lo: Point, hi: Point) -> (Decal, Point) {
    let (left, top) = (lo.0.floor(), lo.1.floor());
    let size = |a: f32, b: f32| (b.ceil() - a).max(1.) as usize;
    let decal = Decal {
        left: left as i32,
        top: top as i32,
        ink: Ink::new(size(left, hi.0), size(top, hi.1)),
    };
    (decal, (left, top))
}
fn around(at: Point, r: Point) -> (Decal, Point) {
    let (d, o) = sheet((at.0 - r.0, at.1 - r.1), (at.0 + r.0, at.1 + r.1));
    (d, (at.0 - o.0, at.1 - o.1))
}
/// A small picture on a dark disc, readable over any card art.
fn badge(ink: &mut Ink, at: Point, r: f32, glyph: Glyph, tint: u32) {
    ink.disc(at, r + 1.5, ink::NIGHT, 0.95);
    ink.disc(at, r, tint, 1.);
    ink.glyph(glyph, at, r * 1.25, ink::NIGHT);
}
pub fn ring(table: &Table, spot: Spot, tone: Tone, step: u8) -> Decal {
    let k = table.scale() as f32;
    let (at, r) = (point(table.at(spot)), point(table.reach(spot)));
    let tint = color(tone);
    let (width, glow) = if step > 1 { (2.8, 0.) } else { (5., 10.) };
    let pad = (width + 3. * glow + 16.) * k;
    let (mut decal, c) = around(at, (r.0 + pad, r.1 + pad));
    let ink = &mut decal.ink;
    // A dark edge keeps the ring visible on bright art and on bright boards.
    ink.ring(c, r, (width + 3.) * k, 0., ink::NIGHT);
    ink.ring(c, r, width * k, glow * k, tint);
    let glyph = match (step, tone) {
        (2, _) => Some(Glyph::Two),
        (3, _) => Some(Glyph::Three),
        _ => None,
    };
    if let Some(glyph) = glyph {
        let rim = (c.0 - r.0 * 0.72, c.1 - r.1 * 0.72);
        badge(ink, rim, 13. * k, glyph, tint);
    }
    if tone == Tone::Lose {
        // Up and away to Bob. Red alone would not say so to everyone.
        badge(ink, (c.0, c.1 - r.1), 15. * k, Glyph::Up, tint);
    }
    decal
}
/// A gold ring outside the usual one. `triple` tells the two reasons apart.
pub fn rare(table: &Table, spot: Spot, triple: bool) -> Decal {
    let k = table.scale() as f32;
    let (at, r) = (point(table.at(spot)), point(table.reach(spot)));
    let r = (r.0 + 9. * k, r.1 + 9. * k);
    let pad = 52. * k;
    let (mut decal, c) = around(at, (r.0 + pad, r.1 + pad));
    let ink = &mut decal.ink;
    ink.ring(c, r, 6.4 * k, 0., ink::NIGHT);
    ink.ring(c, r, 3.8 * k, 14. * k, ink::RARE);
    let glyph = if triple { Glyph::Triple } else { Glyph::Star };
    badge(ink, (c.0, c.1 - r.1), 15. * k, glyph, ink::RARE);
    decal
}
/// Where an arrow leaves one mark and touches another.
fn ends(table: &Table, from: Spot, to: Spot) -> (Point, Point) {
    let (a, b) = (point(table.at(from)), point(table.at(to)));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(1.);
    let (dx, dy) = (dx / len, dy / len);
    let edge = |spot: Spot| {
        let r = point(table.reach(spot));
        1. / (dx / r.0).hypot(dy / r.1)
    };
    let gap = 7. * table.scale() as f32;
    let (s, e) = (edge(from) + gap, edge(to) + gap);
    ((a.0 + dx * s, a.1 + dy * s), (b.0 - dx * e, b.1 - dy * e))
}
fn row(spot: Spot) -> Option<usize> {
    match spot {
        Spot::Card { zone, .. } => Some(zone),
        _ => None,
    }
}
pub fn arrow(table: &Table, from: Spot, to: Spot, tone: Tone) -> Decal {
    let k = table.scale() as f32;
    let (mut a, mut b) = ends(table, from, to);
    let mut bend = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    if row(from).is_some() && row(from) == row(to) {
        // Pass under the row instead of over the cards between the two.
        let r = point(table.reach(from));
        let (c, d) = (point(table.at(from)), point(table.at(to)));
        let side = (d.0 - c.0).signum() * r.0 * 0.45;
        a = (c.0 + side, c.1 + r.1 * 0.98);
        b = (d.0 - side, d.1 + r.1 * 1.04);
        bend = ((a.0 + b.0) / 2., a.1 + 74. * k);
    } else {
        // A slight curve reads as a movement, a straight line as a border.
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let side = if dx < 0. { -0.12 } else { 0.12 };
        bend = (bend.0 + dy * side, bend.1 - dx * side);
    }
    let width = 7.5 * k;
    let pad = width * 6.2;
    let lo = (
        a.0.min(b.0).min(bend.0) - pad,
        a.1.min(b.1).min(bend.1) - pad,
    );
    let hi = (
        a.0.max(b.0).max(bend.0) + pad,
        a.1.max(b.1).max(bend.1) + pad,
    );
    let (mut decal, o) = sheet(lo, hi);
    let to_sheet = |p: Point| (p.0 - o.0, p.1 - o.1);
    decal
        .ink
        .arrow(to_sheet(a), to_sheet(bend), to_sheet(b), width, color(tone));
    decal
}
/// The card as it will look once it lies there.
pub fn ghost(table: &Table, spot: Spot, picture: Option<Picture>) -> Decal {
    let k = table.scale() as f32;
    let (at, r) = (point(table.at(spot)), point(table.reach(spot)));
    let (mut decal, c) = around(at, (r.0 + 14. * k, r.1 + 14. * k));
    let inner = (r.0 - 3. * k, r.1 - 3. * k);
    if let Some(picture) = picture {
        decal.ink.portrait(c, inner, picture, 0.62);
    }
    decal.ink.ring(c, r, 2.6 * k, 3. * k, ink::GO);
    decal
}
/// Everything one cue draws.
pub fn draw<'a>(
    table: &Table,
    cue: &Cue,
    art: &mut dyn FnMut(&str) -> Option<Picture<'a>>,
) -> Decal {
    match &cue.mark {
        Mark::Ring(at, tone) => ring(table, *at, *tone, cue.step),
        Mark::Arrow(from, to, tone) => arrow(table, *from, *to, *tone),
        Mark::Ghost(at, id) => ghost(table, *at, art(id)),
    }
}
/// What a marker with words still has to add to a card that wears a ring.
pub fn beside<'a>(cues: &[Cue], zone: usize, slot: i32, label: &'a str) -> &'a str {
    let ringed = matches!(zone, SHOP | BOARD)
        && cues.iter().any(|c| {
            matches!(c.mark, Mark::Ring(Spot::Card { zone: z, slot: n, .. }, _) if (z, n) == (zone, slot))
        });
    let (verb, rest) = label.split_once(" · ").unwrap_or((label, ""));
    if ringed && matches!(verb, "BUY" | "SELL" | "TARGET" | "FREEZE" | "PLAY") {
        rest
    } else {
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{HAND, Row};
    const ROWS: [Row; 3] = [[500, 367, 129], [500, 686, 129], [475, 895, 105]];
    fn card(zone: usize, slot: i32, count: usize) -> Spot {
        Spot::Card { zone, slot, count }
    }
    fn seen(d: &Decal, x: f64, y: f64) -> f32 {
        let (x, y) = (x - d.left as f64, y - d.top as f64);
        if x < 0. || y < 0. || x >= d.ink.w as f64 || y >= d.ink.h as f64 {
            return 0.;
        }
        d.ink.alpha(x as usize, y as usize)
    }
    #[test]
    fn a_ring_surrounds_its_card_and_leaves_the_art_clear() {
        for (w, h) in [(1280., 720.), (1920., 1080.), (3440., 1440.)] {
            let t = Table { w, h, rows: &ROWS };
            for count in [1, 4, 7] {
                let spot = card(SHOP, count, count as usize);
                let d = ring(&t, spot, Tone::Go, 1);
                let ((x, y), (rx, ry)) = (t.at(spot), t.reach(spot));
                assert!(seen(&d, x + rx, y) > 0.8);
                assert!(seen(&d, x, y + ry) > 0.8);
                assert!(seen(&d, x, y) < 0.01);
            }
        }
    }
    #[test]
    fn no_mark_is_cut_off_at_the_edge_of_its_picture() {
        let t = Table {
            w: 1920.,
            h: 1080.,
            rows: &ROWS,
        };
        let all = [
            ring(&t, Spot::Refresh, Tone::Go, 1),
            ring(&t, card(BOARD, 2, 5), Tone::Lose, 3),
            rare(&t, card(SHOP, 1, 6), true),
            ghost(&t, card(BOARD, 4, 3), None),
            ring(&t, card(BOARD, 2, 5), Tone::Lose, 1),
            arrow(&t, card(HAND, 1, 3), card(BOARD, 7, 7), Tone::Go),
            arrow(&t, card(BOARD, 6, 7), card(BOARD, 1, 7), Tone::Touch),
            arrow(&t, card(BOARD, 1, 7), card(BOARD, 2, 7), Tone::Touch),
            arrow(&t, Spot::Power, card(SHOP, 1, 6), Tone::Go),
        ];
        for (n, d) in all.iter().enumerate() {
            let (w, h) = (d.ink.w, d.ink.h);
            let edge = (0..w)
                .flat_map(|x| [(x, 0), (x, h - 1)])
                .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]))
                .map(|(x, y)| d.ink.alpha(x, y))
                .fold(0., f32::max);
            assert!(edge < 0.03, "mark {n} touches its edge: {edge}");
        }
    }
    #[test]
    fn an_arrow_ends_at_the_card_it_points_to() {
        let t = Table {
            w: 1920.,
            h: 1080.,
            rows: &ROWS,
        };
        let to = card(BOARD, 7, 7);
        let d = arrow(&t, card(HAND, 1, 3), to, Tone::Go);
        let (x, y) = t.at(to);
        assert_eq!(seen(&d, x, y), 0.);
        let near = (0..360).any(|a| {
            let a = f64::from(a).to_radians();
            let (rx, ry) = t.reach(to);
            seen(&d, x + a.cos() * (rx + 14.), y + a.sin() * (ry + 14.)) > 0.8
        });
        assert!(near);
    }
    #[test]
    fn words_go_when_a_ring_says_the_same() {
        let cues = [Cue {
            mark: Mark::Ring(card(SHOP, 2, 4), Tone::Go),
            step: 1,
        }];
        assert_eq!(beside(&cues, SHOP, 2, "BUY"), "");
        assert_eq!(beside(&cues, SHOP, 2, "BUY · TRIPLE"), "TRIPLE");
        assert_eq!(beside(&cues, SHOP, 2, "BUY → PASS"), "BUY → PASS");
        assert_eq!(beside(&cues, SHOP, 3, "BUY"), "BUY");
        assert_eq!(beside(&cues, BOARD, 2, "SELL"), "SELL");
    }
}
