//! Game pieces for the panels: portraits in metal rings, gems, coins and round
//! buttons. The Control Centre draws the same ones.
use super::*;
use mechabob::{
    ink::{self, Glyph, Ink},
    mood::{HEAD, Mood},
};

/// Paper and pen, for things worth remembering.
pub(super) const PAPER: u32 = 0xb8dcee;
pub(super) const PEN: u32 = 0x20223a;
const FACE: &str = "BobAI Grenze";

/// The ring around a portrait, light side first.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Metal {
    Iron,
    Gold,
    /// Support cards of a build.
    Silver,
}
impl Metal {
    pub(super) fn of(golden: bool) -> Self {
        if golden { Self::Gold } else { Self::Iron }
    }
    pub(super) fn shades(self) -> [u32; 2] {
        match self {
            Self::Iron => [0xaab4c6, 0x38445a],
            Self::Gold => [0xffe492, 0x965c18],
            Self::Silver => [0xf6faff, 0x8794ac],
        }
    }
}
/// What a number on a piece counts.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Piece {
    Tier,
    Gold,
    Attack,
    Health,
}
pub(super) type Sign = (Glyph, u32);
pub(super) const UPGRADE: Sign = (Glyph::Up, 0x803a82);
pub(super) const REFRESH: Sign = (Glyph::Refresh, 0x24705c);
/// The picture and colour of a move that has no card.
pub(super) fn sign(kind: &str) -> Option<Sign> {
    Some(match kind {
        "LEVEL" => UPGRADE,
        "ROLL" => REFRESH,
        "FREEZE" => (Glyph::Snow, 0x346ca8),
        "POWER" => (Glyph::Bolt, 0x965222),
        "END_TURN" => (Glyph::Check, 0x8a5a1c),
        _ => return None,
    })
}
/// Numbers short enough for a gem.
pub(super) fn brief(n: i32) -> String {
    match n {
        10_000.. => format!("{}k", n / 1000),
        1000.. => format!("{}.{}k", n / 1000, n % 1000 / 100),
        _ => n.to_string(),
    }
}
/// Tell Windows about the title typeface. Only this process can use it.
pub(super) fn load_font() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let n = 0;
        let size = TITLE_FONT.len() as u32;
        AddFontMemResourceEx(TITLE_FONT.as_ptr().cast(), size, null(), &n);
    });
}
impl Surface {
    /// One line of text in whole pixels, with the middle of its capitals at `mid`.
    #[allow(clippy::too_many_arguments)]
    unsafe fn lettering(
        &self,
        [x, mid, w]: [f32; 3],
        size: f32,
        (face, weight, middle): (&str, i32, f32),
        text: &str,
        style: u32,
        passes: &[(i32, i32, u32)],
    ) -> i32 {
        let k = unit() as f32;
        let em = (size * k).round().max(1.);
        let saved = SaveDC(self.dc);
        SetMapMode(self.dc, MM_TEXT);
        let font = CreateFontW(
            -(em as i32),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            wide(face).as_ptr(),
        );
        SelectObject(self.dc, font);
        let s = wide(text);
        let mut r: RECT = std::mem::zeroed();
        let flags = style | DT_SINGLELINE | DT_NOPREFIX;
        DrawTextW(self.dc, s.as_ptr(), -1, &mut r, flags | DT_CALCRECT);
        let width = r.right;
        let left = (x * k).round() as i32;
        let top = (mid * k - em * middle).round() as i32;
        for &(dx, dy, color) in passes {
            SetTextColor(self.dc, color);
            let mut r = RECT {
                left: left + dx,
                top: top + dy,
                right: left + dx + (w * k).round() as i32,
                bottom: top + dy + 2 * em as i32,
            };
            DrawTextW(self.dc, s.as_ptr(), -1, &mut r, flags | DT_NOCLIP);
        }
        RestoreDC(self.dc, saved);
        DeleteObject(font);
        (width as f32 / k).ceil() as i32
    }
    /// A title on one line, cut short when it does not fit. `mid` is the middle
    /// of its capitals, so titles line up with pieces and buttons.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn title(
        &self,
        x: i32,
        mid: i32,
        w: i32,
        size: i32,
        color: u32,
        text: &str,
        align: u32,
    ) {
        let place = [x as f32, mid as f32, w as f32];
        let style = align | DT_END_ELLIPSIS;
        let face = (FACE, 600, 0.8075);
        self.lettering(
            place,
            size as f32 * 1.14,
            face,
            text,
            style,
            &[(0, 0, color)],
        );
    }
    pub(super) unsafe fn title_width(&self, text: &str, size: i32) -> i32 {
        let face = (FACE, 600, 0.8075);
        self.lettering([0.; 3], size as f32 * 1.14, face, text, 0, &[])
    }
    /// A title over as many lines as it needs. Returns its height.
    pub(super) unsafe fn title_block(
        &self,
        x: i32,
        y: i32,
        w: i32,
        size: i32,
        color: u32,
        text: &str,
    ) -> i32 {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().expect("never empty");
            let longer = format!("{line}{}{word}", if line.is_empty() { "" } else { " " });
            if line.is_empty() || self.title_width(&longer, size) <= w {
                *line = longer;
            } else {
                lines.push(word.to_owned());
            }
        }
        let step = size * 5 / 4;
        for (i, line) in lines.iter().enumerate() {
            let mid = y + step * i as i32 + size * 3 / 5;
            self.title(x, mid, w, size, color, line, DT_LEFT);
        }
        step * lines.len() as i32
    }
    /// White numbers that stay readable on any picture.
    pub(super) unsafe fn carved(&self, cx: f32, cy: f32, size: f32, text: &str) {
        let d = ((size * unit() as f32 * 0.085).round() as i32).max(1);
        let mut passes = vec![];
        for x in -1..=1 {
            for y in -1..=1 {
                if (x, y) != (0, 0) {
                    passes.push((x * d, y * d, 0x140b08));
                }
            }
        }
        passes.push((0, 0, 0xffffff));
        let half = 100.;
        self.lettering(
            [cx - half, cy, 2. * half],
            size,
            ("Segoe UI", 700, 0.724),
            text,
            DT_CENTER,
            &passes,
        );
    }
    /// Soft shapes around a point in design units. `draw` works in pixels: it
    /// gets the middle of its sheet and the pixels in one unit.
    pub(super) unsafe fn soft(
        &self,
        (cx, cy): (f32, f32),
        (rx, ry): (f32, f32),
        draw: impl FnOnce(&mut Ink, (f32, f32), f32),
    ) {
        let k = unit() as f32;
        let (left, top) = (((cx - rx) * k).floor(), ((cy - ry) * k).floor());
        let size = |a: f32, b: f32| (b * k).ceil().max(a + 1.) - a;
        let (w, h) = (size(left, cx + rx), size(top, cy + ry));
        let mut ink = Ink::new(w as usize, h as usize);
        draw(&mut ink, (cx * k - left, cy * k - top), k);
        self.ink(&ink, left as i32, top as i32);
    }
    /// A number on the piece it belongs to in the game.
    pub(super) unsafe fn piece(&self, kind: Piece, cx: f32, cy: f32, r: f32, text: &str) {
        let half = r * if text.len() > 2 { 1.28 } else { 1. };
        self.soft((cx, cy), (half + 3., r * 1.4 + 2.), |ink, c, k| {
            let r = r * k;
            let half = half * k;
            match kind {
                Piece::Tier => {
                    let shield = |k: f32| {
                        [
                            (-0.92, -0.9),
                            (0.92, -0.9),
                            (0.92, 0.32),
                            (0., 1.12),
                            (-0.92, 0.32),
                        ]
                        .map(|(x, y)| (c.0 + x * r * k, c.1 + y * r * k))
                    };
                    ink.solid(&shield(1.24), 0x3a2214);
                    ink.solid(&shield(1.1), 0xf0cd82);
                    ink.solid(&shield(0.94), 0x7c2e80);
                }
                Piece::Gold => {
                    let area =
                        |o: f32| [c.0 - half - o, c.1 - r - o, 2. * (half + o), 2. * (r + o)];
                    ink.plate(area(1.4 * k), r + 1.4 * k, 0x3e220c, 1.);
                    ink.plate(area(0.), r, 0xffe08a, 1.);
                    ink.plate(area(-1.3 * k), r, 0xe2a02e, 1.);
                }
                Piece::Attack | Piece::Health => {
                    let (fill, dark) = if kind == Piece::Attack {
                        (0xc48020, 0x4a300c)
                    } else {
                        (0xbe2634, 0x480e14)
                    };
                    let area =
                        |o: f32| [c.0 - half - o, c.1 - r - o, 2. * (half + o), 2. * (r + o)];
                    ink.plate(area(1.4 * k), r + 1.4 * k, dark, 1.);
                    ink.plate(area(0.), r, fill, 1.);
                    let shine = [c.0 - half * 0.66, c.1 - r * 0.76, half * 1.32, r * 0.6];
                    ink.plate(shine, r * 0.3, 0xffffff, 0.18);
                }
            }
        });
        let up = if kind == Piece::Tier { 0.05 * r } else { 0. };
        // Bold digits are a little over half as wide as they are tall.
        let ems: f32 = text
            .chars()
            .map(|c| if c == '.' { 0.26 } else { 0.58 })
            .sum();
        let size = (r * 1.36).min((2. * half - r * 0.3) / ems.max(0.1));
        self.carved(cx, cy - up, size, text);
    }
    /// A portrait in a metal ring. Returns false without a picture.
    pub(super) unsafe fn medal(
        &self,
        images: &mut Images,
        id: &str,
        (cx, cy): (f32, f32),
        rx: f32,
        metal: Metal,
        light: Option<u32>,
    ) -> bool {
        const TALL: f32 = 1.22;
        let art = images.face(id);
        let ry = rx * TALL;
        let room = if light.is_some() { 13. } else { 3. };
        self.soft((cx, cy), (rx + room, ry + room), |ink, c, k| {
            let r = (rx * k, ry * k);
            let wide = (rx * 0.13).clamp(1.7, 4.5) * k;
            if let Some(color) = light {
                let out = (r.0 + 3. * k, r.1 + 3. * k);
                ink.ring(c, out, 2.6 * k, 4. * k, color);
            }
            ink.oval(c, (r.0 + 1.2 * k, r.1 + 1.2 * k), ink::NIGHT, 1.);
            if let Some(art) = art {
                let (w, h) = art.dimensions();
                let tall = ((w as f32 * TALL) as u32).min(h);
                let top = (h - tall) / 3;
                let art = image::imageops::crop_imm(art, 0, top, w, tall).to_image();
                let picture = (art.as_raw().as_slice(), w as usize, tall as usize);
                let inner = (r.0 - wide * 0.6, r.1 - wide * 0.6);
                ink.portrait(c, inner, picture, 1.);
            } else {
                ink.glyph(Glyph::Star, c, r.0 * 0.9, 0x46587a);
            }
            ink.band(c, r, wide, metal.shades());
        });
        art.is_some()
    }
    /// MechaBob's face in a brass ring.
    pub(super) unsafe fn face(&self, mood: Mood, (cx, cy): (f32, f32), r: f32) {
        const SIDE: u32 = 128;
        static FACES: std::sync::OnceLock<Vec<image::RgbaImage>> = std::sync::OnceLock::new();
        let faces = FACES.get_or_init(|| {
            let cut = |mood: Mood| {
                let whole = image::load_from_memory(mood.picture()).expect("embedded artwork");
                let (x, y, side) = HEAD;
                whole
                    .crop_imm(x, y, side, side)
                    .resize_exact(SIDE, SIDE, image::imageops::FilterType::CatmullRom)
                    .into_rgba8()
            };
            Mood::ALL.map(cut).into()
        });
        let at = Mood::ALL.iter().position(|m| *m == mood).unwrap_or(0);
        self.soft((cx, cy), (r + 3., r + 3.), |ink, c, k| {
            let r = r * k;
            let side = SIDE as usize;
            ink.disc(c, r + 1.2 * k, ink::NIGHT, 1.);
            ink.disc(c, r, 0x1c2c4c, 1.);
            ink.portrait(c, (r, r), (faces[at].as_raw().as_slice(), side, side), 1.);
            ink.band(c, (r, r), (r * 0.12).max(1.4 * k), Metal::Gold.shades());
        });
    }
    /// A round button in a brass ring, for moves without a card.
    pub(super) unsafe fn knob(
        &self,
        (cx, cy): (f32, f32),
        r: f32,
        (glyph, fill): Sign,
        light: Option<u32>,
    ) {
        let room = if light.is_some() { 13. } else { 3. };
        self.soft((cx, cy), (r + room, r + room), |ink, c, k| {
            let r = r * k;
            if let Some(color) = light {
                ink.ring(c, (r + 3. * k, r + 3. * k), 2.6 * k, 4. * k, color);
            }
            ink.disc(c, r + 1.2 * k, ink::NIGHT, 1.);
            ink.disc(c, r, fill, 1.);
            ink.disc((c.0, c.1 - r * 0.32), r * 0.62, 0xffffff, 0.09);
            ink.glyph(glyph, c, r * 1.12, 0xf9ecd6);
            ink.band(c, (r, r), (r * 0.14).max(1.6 * k), Metal::Gold.shades());
        });
    }
    /// A sheet of paper across the panel. Text on it uses `PEN`.
    pub(super) unsafe fn paper(&self, x: i32, y: i32, w: i32, h: i32) {
        self.round(x, y + 2, w, h, 4, 0x100805);
        self.round(x, y, w, h, 4, 0x6896bc);
        self.round(x + 1, y + 1, w - 2, h - 2, 3, PAPER);
    }
    /// From one colour at the top to another at the bottom.
    pub(super) unsafe fn fade(&self, y: i32, h: i32, top: u32, bottom: u32) {
        for i in 0..h {
            let mut color = 0;
            for shift in [0, 8, 16] {
                let (a, b) = ((top >> shift & 255) as i32, (bottom >> shift & 255) as i32);
                color |= (((a * (h - i) + b * i) / h) as u32) << shift;
            }
            self.fill(0, y + i, self.width, 1, color);
        }
    }
}
