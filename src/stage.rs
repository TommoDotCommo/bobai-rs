//! Every overlay window on one picture, exactly where a player would see it.
//! Only previews use this. A running overlay never keeps copies of its windows.
use super::*;
use mechabob::{
    ink::{Glyph, Ink},
    model::State,
    table::{BOARD, HAND, SHOP, Spot, Table},
};
use std::cell::RefCell;

type Layer = (isize, POINT, u8, RgbaImage);
thread_local! {
    static LAYERS: RefCell<Vec<Layer>> = const { RefCell::new(vec![]) };
}
pub(super) fn put(window: HWND, at: POINT, alpha: u8, picture: RgbaImage) {
    LAYERS.with_borrow_mut(|all| {
        let id = window as isize;
        let next = (id, at, alpha, picture);
        match all.iter_mut().find(|l| l.0 == id) {
            Some(old) => *old = next,
            None => all.push(next),
        }
    });
}
pub(super) fn remove(window: HWND) {
    LAYERS.with_borrow_mut(|all| all.retain(|l| l.0 != window as isize));
}
/// Save what a player with this shop would see.
pub(super) fn save(path: &Path, screen: &RECT, s: Option<&State>, images: &mut Images) {
    let (w, h) = (
        (screen.right - screen.left) as u32,
        (screen.bottom - screen.top) as u32,
    );
    // A picture of a real table can be used to check positions. It is never kept.
    let mut out = match env::var_os("BOBAI_SCENE_BACK") {
        Some(p) => image::open(p)
            .expect("read scene background")
            .resize_exact(w, h, FilterType::Triangle)
            .to_rgba8(),
        None => table(w, h, s, images),
    };
    LAYERS.with_borrow(|all| {
        for (_, at, alpha, picture) in all {
            let mut layer = picture.clone();
            for p in layer.pixels_mut() {
                p.0[3] = (p.0[3] as u32 * *alpha as u32 / 255) as u8;
            }
            let x = (at.x - screen.left) as i64;
            let y = (at.y - screen.top) as i64;
            image::imageops::overlay(&mut out, &layer, x, y);
        }
    });
    image::DynamicImage::ImageRgba8(out)
        .to_rgb8()
        .save(path)
        .expect("write scene");
}
/// A plain stand-in for the game's table with the cards of this shop on it.
fn table(w: u32, h: u32, s: Option<&State>, images: &mut Images) -> RgbaImage {
    let mut ink = Ink::new(w as usize, h as usize);
    let rows = Settings::default().rows;
    let t = Table {
        w: w as f64,
        h: h as f64,
        rows: &rows,
    };
    let k = t.scale() as f32;
    let (fw, fh) = (w as f32, h as f32);
    ink.plate([0., 0., fw, fh], 0., 0x1a1512, 1.);
    let half = 640. * k;
    ink.plate(
        [fw / 2. - half, -40., half * 2., fh + 80.],
        44. * k,
        0x4a3728,
        1.,
    );
    ink.plate(
        [
            fw / 2. - half + 26. * k,
            270. * k,
            (half - 26. * k) * 2.,
            440. * k,
        ],
        30. * k,
        0x7a5a3d,
        1.,
    );
    let at = |spot| {
        let (x, y) = t.at(spot);
        (x as f32, y as f32)
    };
    let reach = |spot| {
        let (x, y) = t.reach(spot);
        (x as f32, y as f32)
    };
    for (spot, glyph) in [
        (Spot::Upgrade, Glyph::Up),
        (Spot::Refresh, Glyph::Refresh),
        (Spot::Freeze, Glyph::Snow),
        (Spot::Power, Glyph::Bolt),
    ] {
        let (c, r) = (at(spot), reach(spot));
        let r = (r.0 * 0.78, r.1 * 0.78);
        ink.plate(
            [c.0 - r.0, c.1 - r.1, r.0 * 2., r.1 * 2.],
            16. * k,
            0x2b3d5e,
            1.,
        );
        ink.glyph(glyph, c, 44. * k, 0xf6c25c);
    }
    for c in [at(Spot::Bob), (fw / 2., 826. * k)] {
        ink.plate(
            [c.0 - 72. * k, c.1 - 84. * k, 144. * k, 168. * k],
            60. * k,
            0x33261d,
            1.,
        );
    }
    let (c, r) = (at(Spot::Clock), reach(Spot::Clock));
    ink.plate(
        [c.0 - r.0, c.1 - r.1, r.0 * 2., r.1 * 2.],
        18. * k,
        0x2c211a,
        1.,
    );
    if let Some(s) = s {
        for (zone, cards) in [(SHOP, &s.shop), (BOARD, &s.board), (HAND, &s.hand)] {
            for card in cards.iter() {
                let spot = Spot::Card {
                    zone,
                    slot: card.zone_position,
                    count: cards.len(),
                };
                let (c, r) = (at(spot), reach(spot));
                let r = (r.0 * 0.86, r.1 * 0.86);
                ink.disc(c, 4. * k, 0x33261d, 1.);
                if let Some(art) = guides::crop(images, &card.card_id) {
                    let size = (art.width() as usize, art.height() as usize);
                    ink.portrait(c, r, (art.as_raw(), size.0, size.1), 1.);
                }
                ink.ring(c, r, 5. * k, 0., 0x8d8478);
            }
        }
    }
    RgbaImage::from_raw(w, h, ink.rgba()).expect("table size")
}
