//! The layer on the game table: the next move, rare cards, the last call and
//! answers about a card. Every mark is its own small click-through window, so
//! nothing covers the game and nothing has to be redrawn while it stands still.
use super::*;
use mechabob::{
    answer::Answer,
    cues::{Mark, Tone},
    ink::{self, Glyph, Ink},
    marks::{self, Decal},
    moment::Assist,
    table::{BOARD, SHOP, Spot, Table},
};

/// Fading in takes this long. Marks leave at once, because they are done.
const FADE: f32 = 0.16;
/// How long a rare card keeps pulsing before its ring stands still.
const PULSE: f32 = 1.8;
/// Resting this long on a card asks about it.
const DWELL: u128 = 450;
/// A player who wants to think alone gets more time to read a card.
const DWELL_ALONE: u128 = 1300;
/// Moving on to the next card while an answer is open.
const NEXT: u128 = 140;

/// Seconds since local midnight, the way the game log writes its times.
pub(super) fn now() -> f64 {
    // In a rehearsal the clock on the wall is the one of the recording.
    if let Some(t) = stand_in::clock() {
        return t;
    }
    unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t.wHour as f64 * 3600.
            + t.wMinute as f64 * 60.
            + t.wSecond as f64
            + t.wMilliseconds as f64 / 1000.
    }
}
/// The local date and time, down to the minute.
pub(super) fn date() -> String {
    unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
        )
    }
}
/// A window that keeps its picture, so only its strength changes in a fade.
struct Sprite {
    window: Window,
    picture: Option<Surface>,
    at: POINT,
    size: SIZE,
    born: Instant,
    /// Strength on screen now. Empty while hidden.
    shown: Option<u8>,
    pulse: bool,
    key: String,
}
impl Sprite {
    unsafe fn new(name: &'static str) -> Self {
        Self {
            window: Window::new(name, true),
            picture: None,
            at: POINT { x: 0, y: 0 },
            size: SIZE { cx: 0, cy: 0 },
            born: Instant::now(),
            shown: None,
            pulse: false,
            key: String::new(),
        }
    }
    unsafe fn clear(&mut self) {
        if self.picture.take().is_some() {
            self.window.hide();
        }
        self.shown = None;
        self.key.clear();
    }
    /// Put a finished picture on the screen. Coordinates are screen pixels.
    unsafe fn set(&mut self, key: String, picture: Surface, at: POINT, size: SIZE, pulse: bool) {
        // The same mark in a new place or with new art does not fade in again.
        if self.picture.is_none() || self.key != key {
            self.born = Instant::now();
        }
        self.key = key;
        self.picture = Some(picture);
        (self.at, self.size, self.pulse, self.shown) = (at, size, pulse, None);
    }
    unsafe fn decal(&mut self, key: String, d: &Decal, corner: POINT, pulse: bool) {
        let picture = Surface::pixels_from(&d.ink);
        let at = POINT {
            x: corner.x + d.left,
            y: corner.y + d.top,
        };
        let size = SIZE {
            cx: d.ink.w as i32,
            cy: d.ink.h as i32,
        };
        self.set(key, picture, at, size, pulse);
    }
    /// Move the fade along. Returns true while there is more to come.
    unsafe fn step(&mut self, motion: bool) -> bool {
        let Some(picture) = &self.picture else {
            return false;
        };
        let age = self.born.elapsed().as_secs_f32();
        let mut strength = 1.;
        let mut busy = false;
        if motion {
            let t = (age / FADE).min(1.);
            strength = 1. - (1. - t).powi(3);
            busy = t < 1.;
            if self.pulse && age < PULSE {
                strength *= 0.62 + 0.38 * (age * std::f32::consts::PI * 2. / 0.6).cos();
                busy = true;
            }
        }
        let alpha = (strength * 255.).round() as u8;
        if self.shown != Some(alpha) {
            let first = self.shown.is_none();
            self.window.blit(picture, self.at, self.size, alpha);
            if first {
                self.window.raise();
            }
            self.shown = Some(alpha);
        }
        busy
    }
}
impl Surface {
    /// A picture that already has its final size and transparency.
    unsafe fn pixels_from(ink: &Ink) -> Self {
        let mut s = Self::canvas(ink.w as i32, ink.h as i32, 1.);
        s.marker = true;
        let source = ink.bgra();
        let stride = s.stride;
        for (to, from) in s
            .pixels()
            .chunks_exact_mut(stride)
            .zip(source.chunks_exact(ink.w))
        {
            to[..ink.w].copy_from_slice(from);
        }
        s
    }
    /// Lay a soft picture over what is already drawn. Takes pixels.
    pub(super) unsafe fn ink(&self, ink: &Ink, left: i32, top: i32) {
        let pixels = self.pixels();
        for (j, row) in ink.bgra().chunks_exact(ink.w).enumerate() {
            let y = top + j as i32;
            if !(0..self.rows as i32).contains(&y) {
                continue;
            }
            for (i, p) in row.iter().enumerate() {
                let x = left + i as i32;
                let a = p >> 24;
                if a == 0 || !(0..self.stride as i32).contains(&x) {
                    continue;
                }
                let at = &mut pixels[y as usize * self.stride + x as usize];
                let (new, old) = (p.to_le_bytes(), at.to_le_bytes());
                *at = u32::from_le_bytes(std::array::from_fn(|n| {
                    (new[n] as u32 + old[n] as u32 * (255 - a) / 255).min(255) as u8
                }));
            }
        }
    }
    /// A small picture in a square, in design units.
    pub(super) unsafe fn glyph(&self, glyph: Glyph, x: i32, y: i32, size: i32, color: u32) {
        let n = px(size).max(1);
        let mut ink = Ink::new(n as usize, n as usize);
        let c = n as f32 / 2.;
        ink.glyph(glyph, (c, c), n as f32 * 0.94, color);
        self.ink(&ink, px(x), px(y));
    }
    /// A round mark on a chart. `solid` tells wins from losses without colour.
    pub(super) unsafe fn dot(&self, x: i32, y: i32, r: f32, color: u32, solid: bool) {
        let k = unit() as f32;
        let n = ((r + 3.) * 2. * k).ceil();
        let mut ink = Ink::new(n as usize, n as usize);
        let c = (n / 2., n / 2.);
        ink.disc(c, (r + 2.) * k, ink::NIGHT, 1.);
        if solid {
            ink.disc(c, r * k, color, 1.);
        } else {
            let inner = (r - 1.2) * k;
            ink.ring(c, (inner, inner), 2.4 * k, 0., color);
        }
        let half = (n / 2.).round() as i32;
        self.ink(&ink, px(x) - half, px(y) - half);
    }
}
/// The two short words of the overlay's own colours for a tone.
fn hue(tone: Option<Tone>) -> u32 {
    match tone {
        Some(Tone::Go) => SPARK,
        Some(Tone::Lose) => RED,
        Some(Tone::Touch) => HUD_SILVER,
        Some(Tone::Rare) => GOLD,
        None => LIGHT,
    }
}

/// What the layer needs to know about this moment.
pub(super) struct Scene<'a> {
    pub v: &'a View,
    pub settings: &'a Settings,
    /// The game window in screen pixels.
    pub screen: RECT,
    pub now: f64,
    pub speaks: bool,
    /// The game is there and shown.
    pub live: bool,
    pub pin: Option<&'a Build>,
    /// Pointer in screen pixels, unless it is busy or over a panel.
    pub pointer: Option<POINT>,
}
#[derive(Default)]
struct Ask {
    card: Option<(usize, i32)>,
    since: Option<Instant>,
    open: bool,
}
pub(super) struct Guides {
    marks: Vec<Sprite>,
    rare: Vec<Sprite>,
    call: Sprite,
    answer: Sprite,
    ask: Ask,
    /// Rare cards that were announced already.
    known: Vec<i32>,
    chime: sound::Chime,
}
impl Guides {
    pub(super) unsafe fn new() -> Self {
        Self {
            marks: vec![],
            rare: vec![],
            call: Sprite::new("Last call"),
            answer: Sprite::new("Answer"),
            ask: Ask::default(),
            known: vec![],
            chime: sound::Chime::default(),
        }
    }
    /// Let a preview skip the time a player would rest on a card.
    pub(super) fn rested(&mut self) {
        self.ask.since = Some(Instant::now() - std::time::Duration::from_secs(5));
    }
    pub(super) unsafe fn clear(&mut self) {
        for s in self.marks.iter_mut().chain(&mut self.rare) {
            s.clear();
        }
        self.call.clear();
        self.answer.clear();
        self.ask = Ask::default();
    }
    /// Bring the layer up to date. Returns true while something still moves.
    pub(super) unsafe fn update(&mut self, scene: &Scene, images: &mut Images) -> bool {
        if !scene.live || scene.v.in_combat || scene.v.context.is_empty() {
            self.known.clear();
            self.clear();
            return false;
        }
        let s = scene.settings;
        let r = &scene.screen;
        let corner = POINT {
            x: r.left,
            y: r.top,
        };
        let table = Table {
            w: (r.right - r.left) as f64,
            h: (r.bottom - r.top) as f64,
            rows: &s.rows,
        };
        self.show_marks(scene, &table, corner, images);
        self.show_rare(scene, &table, corner);
        self.show_call(scene, &table, corner);
        self.show_answer(scene, &table, corner);
        let mut busy = false;
        for sprite in self
            .rare
            .iter_mut()
            .chain(&mut self.marks)
            .chain([&mut self.call, &mut self.answer])
        {
            busy |= sprite.step(s.motion);
        }
        busy
    }
    unsafe fn show_marks(
        &mut self,
        scene: &Scene,
        table: &Table,
        corner: POINT,
        images: &mut Images,
    ) {
        let r = &scene.screen;
        let cues = if scene.settings.guides && scene.speaks {
            &scene.v.cues[..]
        } else {
            &[]
        };
        let mut wanted = vec![];
        for cue in cues {
            let ready = match &cue.mark {
                Mark::Ghost(_, id) => images.face(id).is_some(),
                _ => true,
            };
            let place = (r.left, r.top, r.right, r.bottom, scene.settings.rows);
            wanted.push((format!("{cue:?} {ready} {place:?}"), cue));
        }
        for sprite in &mut self.marks {
            if !wanted.iter().any(|(key, _)| *key == sprite.key) {
                sprite.clear();
            }
        }
        for (key, cue) in wanted {
            if self.marks.iter().any(|s| s.key == key) {
                continue;
            }
            let art = match &cue.mark {
                Mark::Ghost(_, id) => images.face(id),
                _ => None,
            };
            let mut pick = |_: &str| {
                art.as_ref().map(|a| {
                    (
                        a.as_raw().as_slice(),
                        a.width() as usize,
                        a.height() as usize,
                    )
                })
            };
            let decal = marks::draw(table, cue, &mut pick);
            let free = match self.marks.iter().position(|s| s.picture.is_none()) {
                Some(i) => i,
                None => {
                    self.marks.push(Sprite::new("Move mark"));
                    self.marks.len() - 1
                }
            };
            self.marks[free].decal(key, &decal, corner, false);
        }
    }
    unsafe fn show_rare(&mut self, scene: &Scene, table: &Table, corner: POINT) {
        let s = scene.settings;
        if scene.v.bare {
            // Still the same cards. They only have no place right now.
            for sprite in &mut self.rare {
                sprite.clear();
            }
            return;
        }
        let found = match &scene.v.build_state {
            Some(state) if s.flash && s.assist != Assist::Late => {
                mechabob::cues::rare(state, scene.pin)
            }
            _ => vec![],
        };
        let mut fresh = found.clone();
        fresh.retain(|r| !self.known.contains(&r.entity));
        // Keep a card that is only being dragged out of the shop for a moment.
        self.known = found.iter().map(|r| r.entity).collect();
        if !fresh.is_empty() && s.sound {
            self.chime.play();
        }
        let r = &scene.screen;
        let key = |v: &mechabob::cues::Rare| {
            let place = (r.left, r.top, r.right, r.bottom, s.rows[SHOP]);
            format!("{v:?} {place:?}")
        };
        for sprite in &mut self.rare {
            if !found.iter().any(|v| key(v) == sprite.key) {
                sprite.clear();
            }
        }
        for v in &found {
            let key = key(v);
            if self.rare.iter().any(|s| s.key == key) {
                continue;
            }
            let decal = marks::rare(table, v.spot, v.triple);
            let free = match self.rare.iter().position(|s| s.picture.is_none()) {
                Some(i) => i,
                None => {
                    self.rare.push(Sprite::new("Rare mark"));
                    self.rare.len() - 1
                }
            };
            // A card that only moved, or that was covered for a moment, is no news.
            let news = fresh.iter().any(|r| r.entity == v.entity);
            self.rare[free].decal(key, &decal, corner, news);
        }
    }
    /// What is still undone, right beside the game's own countdown.
    unsafe fn show_call(&mut self, scene: &Scene, table: &Table, corner: POINT) {
        let v = scene.v;
        if !scene.settings.last_call || !v.clock.closing(scene.now) {
            self.call.clear();
            return;
        }
        let r = &scene.screen;
        let key = format!("{:?} {:?}", v.loose, (r.left, r.top, r.right, r.bottom));
        if self.call.key == key {
            return;
        }
        let (cx, cy) = table.at(Spot::Clock);
        let reach = table.reach(Spot::Clock).0;
        let done = v.loose.is_empty();
        const H: i32 = 40;
        let probe = Surface::new(8, 8);
        let widths: Vec<i32> = v
            .loose
            .iter()
            .map(|l| 34 + probe.width_of(&l.text, 18) + 16)
            .collect();
        let w = if done {
            H
        } else {
            widths.iter().sum::<i32>() + 10
        };
        let pill = Surface::new(w, H);
        if done {
            pill.glyph(Glyph::Check, 9, 9, 22, ink::WON);
        } else {
            // A bright edge toward the clock, where the eye already is.
            pill.fill(w - 5, 0, 5, H, GOLD);
            let mut x = 11;
            for (l, width) in v.loose.iter().zip(widths) {
                pill.glyph(l.glyph, x, 9, 22, ink::RARE);
                pill.line(x + 30, 7, width - 30, 18, LIGHT, &l.text);
                x += width;
            }
        }
        let size = SIZE {
            cx: px(w),
            cy: px(H),
        };
        self.call
            .window
            .shape(&pill, size.cx as usize, size.cy as usize, H);
        let at = POINT {
            x: corner.x + (cx - reach) as i32 - size.cx - px(8),
            y: corner.y + cy as i32 - size.cy / 2,
        };
        self.call.set(key, pill, at, size, false);
    }
    unsafe fn show_answer(&mut self, scene: &Scene, table: &Table, corner: POINT) {
        let answers = &scene.v.answers;
        let under = scene.pointer.filter(|_| scene.settings.ask).and_then(|p| {
            let at = ((p.x - corner.x) as f64, (p.y - corner.y) as f64);
            [SHOP, BOARD].into_iter().find_map(|zone| {
                let count = answers.iter().find(|a| a.zone == zone)?.count;
                let slot = table.card(zone, count, at)?;
                answers.iter().find(|a| (a.zone, a.slot) == (zone, slot))
            })
        });
        let Some(answer) = under else {
            self.ask = Ask::default();
            self.answer.clear();
            return;
        };
        let card = Some((answer.zone, answer.slot));
        if self.ask.card != card {
            self.ask.card = card;
            self.ask.since = Some(Instant::now());
            self.answer.clear();
        }
        let wait = match scene.settings.assist {
            _ if self.ask.open => NEXT,
            Assist::Late => DWELL_ALONE,
            _ => DWELL,
        };
        if self
            .ask
            .since
            .is_none_or(|t| t.elapsed().as_millis() < wait)
        {
            return;
        }
        self.ask.open = true;
        let r = &scene.screen;
        let key = format!("{answer:?} {:?}", (r.left, r.top, r.right, r.bottom));
        if self.answer.key == key {
            return;
        }
        let spot = Spot::Card {
            zone: answer.zone,
            slot: answer.slot,
            count: answer.count,
        };
        let ((x, y), (_, ry)) = (table.at(spot), table.reach(spot));
        let (bubble, w, h) = bubble(answer);
        let size = SIZE {
            cx: px(w),
            cy: px(h),
        };
        self.answer
            .window
            .shape(&bubble, size.cx as usize, size.cy as usize, h);
        // Above the shop and below the board, so it never covers the other row.
        let gap = f64::from(px(12));
        let top = if answer.zone == SHOP {
            y - ry - gap - f64::from(size.cy)
        } else {
            y + ry + gap
        };
        let at = POINT {
            x: (corner.x + x as i32 - size.cx / 2)
                .min(r.right - size.cx)
                .max(r.left),
            y: (corner.y + top as i32).min(r.bottom - size.cy).max(r.top),
        };
        self.answer.set(key, bubble, at, size, false);
    }
}
/// One headline and at most three facts.
unsafe fn bubble(a: &Answer) -> (Surface, i32, i32) {
    let probe = Surface::new(8, 8);
    let w = a
        .facts
        .iter()
        .map(|(_, text)| probe.width_of(text, 15) + 60)
        .chain([probe.title_width(&a.title, 21) + 36])
        .max()
        .unwrap_or(120)
        .clamp(120, 330);
    let h = 42 + a.facts.len() as i32 * 25 + if a.facts.is_empty() { 0 } else { 5 };
    let s = Surface::new(w, h);
    s.lamp(42);
    s.title(17, 22, w - 30, 21, hue(a.tone), &a.title, DT_LEFT);
    for (i, (glyph, text)) in a.facts.iter().enumerate() {
        let y = 41 + i as i32 * 25;
        s.glyph(*glyph, 16, y + 1, 19, ASH);
        s.line(44, y, w - 50, 15, LIGHT, text);
    }
    (s, w, h)
}
/// The painted part of a card, as straight RGBA.
pub(super) fn crop(images: &mut Images, id: &str) -> Option<RgbaImage> {
    let power = images.powers.contains(id);
    // The size it has on disk, whatever the size of the game.
    let full = images.read_on(id, design(256), design(388), CLEAR)?;
    let (w, h) = full.dimensions();
    let at = |v: u32, of: u32, base: u32| v * of / base;
    // A hero is a square painting without a frame.
    let [x, y, wide, high, base] = if w == h {
        [30, 4, 180, 242, 256]
    } else if power {
        [93, 75, 70, 86, 388]
    } else {
        [81, 42, 104, 140, 388]
    };
    let mut art = image::imageops::crop_imm(
        full,
        at(x, w, 256),
        at(y, h, base),
        at(wide, w, 256),
        at(high, h, base),
    )
    .to_image();
    // Stored for Windows as blue, green, red.
    for p in art.pixels_mut() {
        p.0.swap(0, 2);
    }
    Some(art)
}

/// A short soft sound for a card that must not be missed.
mod sound {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    #[derive(Default)]
    pub struct Chime {
        wave: Vec<u8>,
    }
    impl Chime {
        pub unsafe fn play(&mut self) {
            if self.wave.is_empty() {
                self.wave = wave();
            }
            // Windows reads the sound while it plays. The buffer is never changed
            // after this, and dropping it stops the sound first.
            PlaySoundW(
                self.wave.as_ptr().cast(),
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
    impl Drop for Chime {
        fn drop(&mut self) {
            unsafe {
                PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
            }
        }
    }
    /// Two quiet bell notes, a fifth apart.
    fn wave() -> Vec<u8> {
        const RATE: u32 = 22_050;
        let n = RATE as usize * 45 / 100;
        let mut data = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let note = |start: f32, hz: f32| {
                let t = t - start;
                if t < 0. {
                    return 0.;
                }
                let attack = (t / 0.006).min(1.);
                let body = (std::f32::consts::TAU * hz * t).sin();
                let bright =
                    0.25 * (std::f32::consts::TAU * hz * 2.76 * t).sin() * (-t * 22.).exp();
                attack * (-t * 9.).exp() * (body + bright)
            };
            let v = 0.13 * (note(0., 784.) + note(0.09, 1175.));
            data.extend(((v * 32767.) as i16).to_le_bytes());
        }
        let size = data.len() as u32;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + size).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(RATE.to_le_bytes());
        out.extend((RATE * 2).to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"data");
        out.extend(size.to_le_bytes());
        out.extend(data);
        out
    }
}
