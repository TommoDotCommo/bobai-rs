//! Drawing primitives and information hierarchy for the click-through panels.
use super::*;
pub(super) const HEAD: i32 = 42;
pub(super) const NAV: i32 = 40;
pub(super) const TRACK_HEAD: i32 = 80;
/// Height of the line about the average board, with the space above it.
pub(super) const PACE: i32 = 49;
pub(super) const HUD_LILAC: u32 = 0xffb0c8;
pub(super) const HUD_SKY: u32 = 0xffc979;
pub(super) const TILE: u32 = 0x37222a;
/// Raised above a tile: buttons and the active tab.
pub(super) const RAISED: u32 = 0x57383f;
const VIOLET: u32 = 0x532f38;
pub(super) const TEAL: u32 = 0x3b3a20;
const AMBER: u32 = 0x27343f;
const BERRY: u32 = 0x36233f;
const NAVY: u32 = 0x4a3222;
pub(super) fn tint(color: u32) -> u32 {
    match color {
        MINT => TEAL,
        GOLD => AMBER,
        RED => BERRY,
        HUD_LILAC => VIOLET,
        HUD_SKY => NAVY,
        _ => RAISED,
    }
}
/// Tribe names arrive in capitals from the card data.
pub(super) fn calm(text: &str) -> String {
    text.split_inclusive(|c: char| !c.is_alphabetic())
        .map(|word| {
            let letters = word.trim_end_matches(|c: char| !c.is_alphabetic());
            if letters == "MECHANICAL" {
                return word.replace("MECHANICAL", "Mech");
            }
            if letters.len() < 4 || letters.chars().any(|c| !c.is_ascii_uppercase()) {
                return word.to_owned();
            }
            word[..1].to_owned() + &word[1..].to_ascii_lowercase()
        })
        .collect()
}
/// Late boards have stats too long for a thumbnail.
fn short(n: i32) -> String {
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else {
        n.to_string()
    }
}
/// The imperative in front of a recommended card, such as Buy or Play.
fn verb(text: &str) -> Option<(&str, &str)> {
    let (word, rest) = text.split_once(' ')?;
    matches!(
        word,
        "Buy" | "Play" | "Sell" | "Pass" | "Pick" | "Activate" | "Use" | "Consider"
    )
    .then_some((word, rest))
}

impl Surface {
    pub(super) unsafe fn row_tile(&self, y: i32, h: i32, live: bool) {
        self.round(8, y, 336, h, 12, if live { TEAL } else { TILE });
    }
    pub(super) unsafe fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        if !self.marker {
            return self.smooth(x, y, w, h, r, c);
        }
        let brush = CreateSolidBrush(c);
        let old = SelectObject(self.dc, brush);
        let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
        RoundRect(self.dc, x, y, x + w + 1, y + h + 1, 2 * r, 2 * r);
        SelectObject(self.dc, pen);
        SelectObject(self.dc, old);
        DeleteObject(brush);
    }
    /// Rounded rectangle with soft corners, drawn at screen resolution.
    unsafe fn smooth(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        let k = unit() as f32;
        let (left, top, right, bottom) = (px(x), px(y), px(x + w), px(y + h));
        let (fw, fh) = ((right - left) as f32, (bottom - top) as f32);
        let r = (r as f32 * k).min(fw / 2.).min(fh / 2.);
        let color = rgb(c);
        let pixels = self.pixels();
        for j in top.max(0)..bottom.min(self.rows as i32) {
            for i in left.max(0)..right.min(self.stride as i32) {
                let p = &mut pixels[j as usize * self.stride + i as usize];
                let a = cover((i - left) as f32 + 0.5, (j - top) as f32 + 0.5, fw, fh, r);
                if a >= 1. {
                    *p = color;
                } else if a > 0. {
                    let (old, new) = (p.to_le_bytes(), color.to_le_bytes());
                    *p = u32::from_le_bytes(std::array::from_fn(|n| {
                        (old[n] as f32 * (1. - a) + new[n] as f32 * a) as u8
                    }));
                }
            }
        }
    }
    pub(super) unsafe fn wash(&self, y: i32, h: i32, left: u32, right: u32) {
        for i in 0..64 {
            let mut rgb = 0;
            for shift in [0, 8, 16] {
                let a = (left >> shift) & 255;
                let b = (right >> shift) & 255;
                rgb |= ((a * (64 - i) + b * i) / 64) << shift;
            }
            let x = self.width * i as i32 / 64;
            self.fill(x, y, self.width * (i as i32 + 1) / 64 - x, h, rgb);
        }
    }
    pub(super) unsafe fn center(&self, x: i32, y: i32, w: i32, size: i32, c: u32, t: &str) {
        self.draw_text(
            x,
            y,
            w,
            size,
            c,
            true,
            t,
            DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
    pub(super) unsafe fn pill(&self, x: i32, y: i32, w: i32, color: u32, t: &str) {
        self.round(x, y, w, 25, 7, tint(color));
        self.center(x + 2, y + 2, w - 4, 15, color, t);
    }
    pub(super) unsafe fn advisor_header(
        &self,
        v: &View,
        s: &Settings,
        align: bool,
        quiet: bool,
        notice: Option<&str>,
    ) {
        self.fill(0, 0, ADVISOR_WIDTH, HEAD, BAR);
        self.fill(0, HEAD - 1, ADVISOR_WIDTH, 1, EDGE);
        if align {
            self.text(
                12,
                10,
                290,
                15,
                GOLD,
                true,
                "Align   ·   Scroll to move   ·   Right-click to exit",
            );
        } else {
            let size = px(26);
            let saved = SaveDC(self.dc);
            SetMapMode(self.dc, MM_TEXT);
            DrawIconEx(
                self.dc,
                px(10),
                px(8),
                app_icon(size),
                size,
                size,
                0,
                null_mut(),
                DI_NORMAL,
            );
            RestoreDC(self.dc, saved);
            let over = v.context.is_empty() && v.story.is_some();
            let (title, color) = if let Some(notice) = notice {
                (notice, MINT)
            } else if v.in_combat {
                ("Combat", GOLD)
            } else if over {
                ("Last game", LIGHT)
            } else if quiet {
                ("Your turn", LIGHT)
            } else if v.ready() && !v.rivals.is_empty() {
                ("Next fight", LIGHT)
            } else if v.picking {
                ("Choose", MINT)
            } else if v.plan.is_empty() {
                ("BobAI", LIGHT)
            } else {
                ("Your move", LIGHT)
            };
            self.line(45, 9, 156, 18, color, title);
            self.round(207, 7, 86, 28, 8, RAISED);
            self.center(
                207,
                11,
                86,
                14,
                LIGHT,
                if over {
                    "Replay"
                } else if s.focus {
                    "Details"
                } else {
                    "Focus"
                },
            );
        }
        self.center(300, 5, 40, 21, DIM, if s.compact { "+" } else { "−" });
        self.center(340, 5, 34, 21, DIM, "×");
    }
    pub(super) unsafe fn tracker_header(
        &self,
        tab: usize,
        index: usize,
        pages: &[Page],
        folded: bool,
        pin: Option<bool>,
    ) {
        self.fill(0, 0, TRACKER_WIDTH, NAV, BAR);
        self.center(0, 9, 22, 16, DIM, "⠿");
        for (i, name) in TABS.iter().enumerate() {
            let x = 22 + i as i32 * TAB_WIDTH;
            if i == tab {
                self.round(x, 5, TAB_WIDTH, 30, 8, RAISED);
                self.round(x + 14, 32, TAB_WIDTH - 28, 3, 1, GOLD);
            }
            self.center(
                x,
                9,
                TAB_WIDTH,
                14,
                if i == tab { LIGHT } else { DIM },
                name,
            );
        }
        self.center(328, 6, 24, 20, LIGHT, if folded { "+" } else { "−" });
        if tab == 4
            && let Some(p) = pages.get(index)
        {
            self.meta_header(pages, p);
            return;
        }
        if let Some(active) = pin {
            self.pill(
                173,
                NAV + 7,
                66,
                if active { MINT } else { GOLD },
                if active { "Unpin" } else { "Pin" },
            );
        }
        if pages.len() > 1 {
            self.center(0, NAV, 32, 26, DIM, "‹");
            self.center(320, NAV, 32, 26, DIM, "›");
            self.pill(244, NAV + 7, 76, LIGHT, "Browse ▾");
        }
        let title = &calm(pages.get(index).map_or(TABS[tab], |p| &p.title));
        if pin.is_some() {
            let size = if self.text(400, 0, 137, 16, LIGHT, true, title) <= 22 {
                16
            } else {
                14
            };
            let h = self.text(400, 0, 137, size, LIGHT, true, title);
            self.text(
                32,
                NAV + ((TRACK_HEAD - NAV - h) / 2).max(0),
                137,
                size,
                LIGHT,
                true,
                title,
            );
        } else {
            self.draw_text(
                32,
                NAV + 7,
                if pages.len() > 1 { 209 } else { 292 },
                18,
                LIGHT,
                true,
                title,
                DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
        self.fill(14, TRACK_HEAD - 1, 324, 1, EDGE);
    }
    pub(super) unsafe fn advice(
        &self,
        v: &View,
        s: &Settings,
        images: &mut Images,
        top: i32,
        steps: &mut Vec<(i32, i32, usize)>,
    ) -> i32 {
        if s.compact || v.in_combat || v.plan.is_empty() {
            return top
                + self.text(
                    16,
                    top,
                    346,
                    if v.in_combat { 20 } else { 21 },
                    LIGHT,
                    true,
                    &v.advice.name,
                )
                + 3;
        }
        let first = &v.plan[0];
        let pic = s.images && self.art(images, &v.advice.art, 10, top + 2, 62, 88);
        let x = if pic { 82 } else { 16 };
        let width = 362 - x;
        let (action, name) = verb(&v.advice.name).unwrap_or(("", &v.advice.name));
        let mut y = top + 3;
        let mut dx = x;
        // The one loud element on the panel is what to do next.
        if !action.is_empty() {
            let w = self.width_of(action, 16) + 22;
            self.round(x, y, w, 26, 8, MINT);
            self.center(x, y + 2, w, 16, BG, action);
            dx += w + 9;
        }
        // Separate only explicit slot and cost fields. Preserve free-form reasons.
        let mut detail = v.advice.detail.as_str();
        let mut facts = vec![];
        for _ in 0..3 {
            let (part, rest) = detail.split_once('·').unwrap_or((detail, ""));
            let part = part.trim();
            let slot = part.split_once(' ').is_some_and(|(k, n)| {
                matches!(k, "Shop" | "Board" | "Hand" | "Offer") && n.parse::<usize>().is_ok()
            });
            let gold = part
                .strip_suffix('g')
                .is_some_and(|n| n.parse::<i32>().is_ok());
            let stats = part
                .split_once('/')
                .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok());
            if !slot && !gold && !stats {
                break;
            }
            facts.push((
                if gold {
                    format!("{} gold", part.trim_end_matches('g'))
                } else {
                    part.to_owned()
                },
                if gold { GOLD } else { LIGHT },
            ));
            detail = rest.trim();
        }
        for (fact, color) in &facts {
            let w = self.width_of(fact, 15);
            if dx + w > 364 {
                break;
            }
            self.line(dx, y + 3, w + 4, 15, *color, fact);
            dx += w + 12;
        }
        let close = first.comparison.confidence == "Close call";
        if close && s.focus && dx + 74 <= 364 {
            self.draw_text(288, y + 3, 76, 14, HUD_SKY, true, "Close call", DT_RIGHT);
        }
        if dx > x {
            y += 30;
        }
        y += self.text(x, y, width, 22, LIGHT, true, name) + 1;
        // An effect target arrives as "0g → board 4".
        let target = detail
            .split_once("→ board ")
            .filter(|(cost, _)| cost.trim().ends_with('g'))
            .map(|(_, slot)| format!("On board slot {slot}"));
        let detail = target.as_deref().unwrap_or(detail);
        let then = if bobai::cues::implied(&v.plan, 1.min(v.plan.len() - 1)) {
            if detail.is_empty() {
                "Then play it".to_owned()
            } else {
                format!("{detail} · then play it")
            }
        } else {
            detail.to_owned()
        };
        if !then.is_empty() {
            y += self.text(x, y, width, 15, DIM, false, &then) + 3;
        }
        if pic {
            y = y.max(top + 92);
        }
        // The same numbers as on the table.
        let later: Vec<_> = bobai::cues::steps(&v.plan).enumerate().skip(1).collect();
        if !later.is_empty() {
            y += 4;
            self.fill(16, y, 346, 1, EDGE);
            y += 7;
            for (n, i) in later {
                let start = y;
                self.round(16, y, 22, 22, 11, RAISED);
                self.center(16, y + 1, 22, 14, LIGHT, &(n + 1).to_string());
                y += self
                    .text(47, y, 316, 16, LIGHT, true, &v.plan[i].text)
                    .max(22)
                    + 4;
                steps.push((start, y, i));
            }
        }
        let cmp = &first.comparison;
        let alt = cmp.choices.get(1).map_or("", |v| v.text.as_str());
        // The runner-up is often simply the next step. Say it once.
        let next = bobai::cues::steps(&v.plan)
            .skip(1)
            .any(|i| v.plan[i].text == alt);
        if !alt.is_empty() && (!s.focus || close && !next) {
            let label = if s.focus {
                "Or start with"
            } else {
                cmp.confidence.as_str()
            };
            let lead = self.width_of(label, 15) + 12;
            let h = self.text(400, 0, 326 - lead, 15, LIGHT, true, alt).max(20);
            self.round(10, y, 358, h + 11, 9, TILE);
            self.line(22, y + 5, lead, 15, DIM, label);
            self.text(22 + lead, y + 5, 326 - lead, 15, LIGHT, true, alt);
            y += h + 14;
        }
        y
    }
    /// Something the player wanted to be told at this moment, in their words.
    pub(super) unsafe fn reminder(&self, y: i32, text: &str) -> i32 {
        let h = self.text(400, 0, 306, 16, LIGHT, true, text).max(20);
        self.round(10, y + 2, 358, h + 14, 9, 0x2c3f4d);
        self.glyph(
            bobai::ink::Glyph::Note,
            17,
            y + 2 + (h + 14 - 20) / 2,
            20,
            bobai::ink::RARE,
        );
        self.text(48, y + 9, 306, 16, LIGHT, true, text);
        y + h + 22
    }
    /// The panel while the player thinks alone. One line, nothing to solve.
    pub(super) unsafe fn quiet(&self, y: i32, assist: bobai::moment::Assist) -> i32 {
        use bobai::moment::Assist;
        let text = match assist {
            Assist::Late => "BobAI speaks up before the shop closes.",
            _ => "Pause for a moment to see the next move.",
        };
        self.text(16, y + 2, 346, 16, DIM, false, text) + y + 8
    }
    /// The turn is done. Show who is next instead of an empty plan.
    pub(super) unsafe fn next_fight(
        &self,
        top: i32,
        v: &View,
        mut images: Option<&mut Images>,
    ) -> i32 {
        let mut y = top + 2;
        let both = v.rivals.len() > 1;
        for (i, r) in v.rivals.iter().enumerate() {
            if i > 0 {
                self.fill(16, y + 1, 346, 1, EDGE);
                y += 7;
            }
            // A face is known before its name is read.
            let pic = images
                .as_deref_mut()
                .is_some_and(|art| self.face(art, &r.card_id, 14, y + 1, 42, false));
            let x = if pic { 64 } else { 16 };
            self.pill(
                306,
                y + 1,
                56,
                if r.hp <= 10 { RED } else { LIGHT },
                &format!("♥ {}", r.hp),
            );
            self.pill(238, y + 1, 62, LIGHT, &format!("Tier {}", r.tier));
            let name = self.width_of(&r.hero, 17);
            let width = 230 - x;
            self.draw_text(
                x,
                y + if name > width { 2 } else { 1 },
                width,
                if name > width { 14 } else { 17 },
                LIGHT,
                true,
                &r.hero,
                DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            let who = match (both, r.partner) {
                (true, false) => "You · ",
                (true, true) => "Partner · ",
                _ => "",
            };
            let known = !r.tribe.is_empty() && r.age.is_some();
            let tribe = if known {
                format!("{} · ", calm(&r.tribe))
            } else {
                String::new()
            };
            let lead = format!("{who}{tribe}");
            let used = self.width_of(&lead, 14).min(200);
            self.line(x, y + 30, used + 4, 14, DIM, &lead);
            // An old board is the one thing here that can mislead.
            let old = r.stale() && r.age.is_some();
            self.line(
                x + used,
                y + 30,
                362 - x - used,
                14,
                if old { GOLD } else { DIM },
                &r.seen(),
            );
            y += 53;
            if r.board.is_empty() {
                continue;
            }
            const STEP: i32 = 50;
            for (n, c) in r.board.iter().take(7).enumerate() {
                let x = 13 + n as i32 * STEP;
                let shown = images
                    .as_deref_mut()
                    .is_some_and(|art| self.face(art, &c.card_id, x + 3, y, 44, c.golden));
                self.center(
                    x - 3,
                    y + if shown { 44 } else { 0 },
                    STEP + 6,
                    13,
                    if c.golden { GOLD } else { LIGHT },
                    &format!("{}/{}", short(c.attack), short(c.health)),
                );
            }
            y += if images.is_some() { 62 } else { 22 };
        }
        y
    }
    /// The finished game: place, every fight, what turned it and what to try.
    pub(super) unsafe fn story(&self, top: i32, story: &bobai::story::Story) -> i32 {
        use bobai::ink::{self, Glyph};
        let mut y = top + 2;
        let color = match story.place {
            1 => GOLD,
            _ if story.good() => MINT,
            _ => LIGHT,
        };
        let head = story.headline();
        self.line(16, y - 8, 100, 40, color, &head);
        let x = 16 + self.width_of(&head, 40) + 14;
        self.draw_text(
            x,
            y,
            362 - x,
            17,
            LIGHT,
            true,
            &story.hero,
            DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        let build = if story.build.is_empty() {
            format!("{} turns", story.turn)
        } else {
            format!("{} · {} turns", story.build, story.turn)
        };
        self.draw_text(
            x,
            y + 22,
            362 - x,
            14,
            DIM,
            false,
            &build,
            DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        y += 50;
        if story.beats.len() > 1 {
            const H: i32 = 62;
            self.round(10, y, 358, H + 52, 10, TILE);
            self.line(20, y + 5, 150, 12, DIM, "Chance to win");
            for (x, word, color, solid) in
                [(258, "Won", ink::GO, true), (310, "Lost", ink::LOSE, false)]
            {
                self.dot(x, y + 14, 4., color, solid);
                self.line(x + 9, y + 5, 40, 12, DIM, word);
            }
            y += 18;
            let n = story.beats.len() as i32 - 1;
            let at = |i: usize| 30 + 318 * i as i32 / n;
            // Height is the chance the boards gave you. The mark is the result.
            let level = |win: i32| y + 10 + H - H * win / 100;
            self.fill(20, level(50), 338, 1, 0x57383f);
            let points: Vec<(i32, i32)> = story
                .beats
                .iter()
                .enumerate()
                .filter_map(|(i, b)| Some((at(i), level(b.win?))))
                .collect();
            self.path(&points, 0x8a6a74);
            let turned = story.at;
            for (i, b) in story.beats.iter().enumerate() {
                let (x, y0) = (at(i), level(b.win.unwrap_or(50)));
                match b.won {
                    Some(true) => self.dot(x, y0, 5.5, ink::GO, true),
                    Some(false) => self.dot(x, y0, 5.5, ink::LOSE, false),
                    None => self.dot(x, y0, 3., 0xb8b0cf, true),
                }
                let near = turned.is_some_and(|t| (t - b.turn).abs() == 1);
                if (i == 0 || i as i32 == n) && !near || turned == Some(b.turn) {
                    let tone = if turned == Some(b.turn) { LIGHT } else { DIM };
                    self.center(x - 20, y + H + 15, 40, 12, tone, &b.turn.to_string());
                }
            }
            y += H + 42;
        }
        if let Some(turning) = &story.turning {
            y += self.text(16, y, 346, 15, LIGHT, true, turning) + 7;
        }
        if let Some(lesson) = &story.lesson {
            self.glyph(Glyph::Note, 15, y + 1, 19, ink::RARE);
            y += self.text(
                42,
                y,
                320,
                15,
                LIGHT,
                false,
                &format!("Next time: {lesson}"),
            ) + 6;
        }
        y
    }
    /// The face on a card in a circle. Easier to know at this size than a card.
    unsafe fn face(
        &self,
        images: &mut Images,
        id: &str,
        x: i32,
        y: i32,
        size: i32,
        golden: bool,
    ) -> bool {
        use bobai::ink::{self, Ink};
        let Some(art) = guides::crop(images, id) else {
            return false;
        };
        let (w, h) = art.dimensions();
        let top = h.saturating_sub(w) / 3;
        let art = image::imageops::crop_imm(&art, 0, top, w, w.min(h)).to_image();
        let n = px(size).max(4);
        let mut ink = Ink::new(n as usize, n as usize);
        let c = n as f32 / 2.;
        let r = c - 1.5;
        let picture = (art.as_raw().as_slice(), w as usize, w.min(h) as usize);
        ink.portrait((c, c), (r, r), picture, 1.);
        let edge = if golden { ink::RARE } else { 0x57496a };
        ink.ring((c, c), (r, r), 1.8 * unit() as f32, 0., edge);
        self.ink(&ink, px(x), px(y));
        true
    }
    /// A thin joined line in design units.
    unsafe fn path(&self, points: &[(i32, i32)], color: u32) {
        if points.len() < 2 {
            return;
        }
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(self.dc, pen);
        MoveToEx(self.dc, points[0].0, points[0].1, null_mut());
        for p in &points[1..] {
            LineTo(self.dc, p.0, p.1);
        }
        SelectObject(self.dc, old);
        DeleteObject(pen);
    }
    pub(super) unsafe fn width_of(&self, text: &str, size: i32) -> i32 {
        self.draw_text(
            0,
            0,
            500,
            size,
            LIGHT,
            true,
            text,
            DT_SINGLELINE | DT_CALCRECT,
        )
    }
    /// A quiet stat tile. Only the value carries colour.
    pub(super) unsafe fn stat(&self, x: i32, y: i32, w: i32, label: &str, value: &str, color: u32) {
        self.round(x, y, w, 50, 9, TILE);
        self.center(x, y + 4, w, 13, DIM, label);
        self.center(x, y + 19, w, 21, color, value);
    }
    pub(super) unsafe fn fight_summary(&self, y: i32, fight: &bobai::view::FightSummary) -> i32 {
        let [w, t, l] = fight.odds;
        let title = self.text(16, y, 346, 18, LIGHT, true, fight.title);
        let y = y + title;
        let y = y + self.text(16, y, 346, 15, DIM, false, &fight.matchup) + 4;
        self.line(
            16,
            y,
            346,
            16,
            LIGHT,
            &format!("Win {w}%   ·   Tie {t}%   ·   Loss {l}%"),
        );
        self.bar(y + 25, fight.odds);
        y + 42
    }
    /// The whole board as one number beside the average. No verdict while there
    /// is still Gold to spend: the average counts boards that go into a fight.
    pub(super) unsafe fn pace(&self, y: i32, p: &bobai::pace::Pace, done: bool) -> i32 {
        use bobai::pace::Standing;
        let color = match p.standing() {
            _ if !done => DIM,
            Standing::Ahead => MINT,
            Standing::Usual => LIGHT,
            Standing::Behind => RED,
        };
        let own = format!("Board {}", short(p.stats.min(i64::from(i32::MAX)) as i32));
        self.line(16, y, 150, 16, LIGHT, &own);
        if done {
            let x = 16 + self.width_of(&own, 16) + 10;
            self.line(x, y + 1, 190 - x, 15, color, p.standing().name());
        }
        self.draw_text(
            190,
            y + 1,
            172,
            15,
            DIM,
            false,
            &format!("Average on turn {}: {}", p.turn, short(p.average)),
            DT_RIGHT | DT_SINGLELINE,
        );
        let y = y + 27;
        self.round(16, y, 346, 6, 3, RAISED);
        let w = 346 * p.fill() / 100;
        if w >= 6 {
            self.round(16, y, w, 6, 3, color);
        }
        self.fill(188, y - 3, 2, 12, LIGHT);
        y + 16
    }
    pub(super) unsafe fn odds(&self, y: i32, note: &str, odds: [i32; 3]) -> i32 {
        let [w, t, l] = odds;
        for (x, label, n, color, align) in [
            (16, "Win", w, MINT, DT_LEFT),
            (133, "Tie", t, DIM, DT_CENTER),
            (252, "Loss", l, RED, DT_RIGHT),
        ] {
            self.draw_text(
                x,
                y,
                110,
                22,
                color,
                true,
                &format!("{label} {n}%"),
                align | DT_SINGLELINE,
            );
        }
        self.bar(y + 33, odds);
        y + 48 + self.text(16, y + 48, 346, 15, DIM, false, note)
    }
    /// Win, tie and loss as one bar that adds up to the whole width.
    unsafe fn bar(&self, y: i32, [w, t, _]: [i32; 3]) {
        self.round(16, y, 346, 8, 4, RED);
        let tie = 346 * (w + t) / 100;
        if t > 0 && tie >= 8 {
            self.round(16, y, tie, 8, 4, 0x8a7a80);
        }
        let win = 346 * w / 100;
        if win >= 8 {
            self.round(16, y, win, 8, 4, MINT);
        }
    }
    pub(super) unsafe fn special_row(&self, top: i32, item: &TrackerRow) -> Option<i32> {
        let y = top + 4;
        match item {
            TrackerRow::Budget {
                gold,
                refresh,
                free,
                rolls,
                reserve,
            } => {
                for (i, (title, val, color)) in [
                    ("Gold", *gold, GOLD),
                    ("Refresh", *refresh, LIGHT),
                    ("Free", *free, if *free > 0 { MINT } else { LIGHT }),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = 8 + i as i32 * 114;
                    let value = if title == "Refresh" {
                        format!("{val}g")
                    } else {
                        val.to_string()
                    };
                    self.stat(x, y, 108, title, &value, color);
                }
                self.row_tile(y + 54, 64, false);
                self.pill(
                    20,
                    y + 60,
                    106,
                    MINT,
                    &format!("{rolls} refresh{}", if *rolls == 1 { "" } else { "es" }),
                );
                self.text(
                    137,
                    y + 61,
                    191,
                    16,
                    LIGHT,
                    true,
                    &format!("Keep {reserve}g for a minion"),
                );
                let note = if gold < reserve {
                    format!("You need {}g more for a minion.", reserve - gold)
                } else if *rolls == 0 {
                    "Refresh and you can’t afford a minion.".into()
                } else if *free > 0 {
                    format!("Includes {free} free. Assumes no sales.")
                } else {
                    "Assumes no sales or discounts.".into()
                };
                self.text(20, y + 90, 312, 16, DIM, false, &note);
                Some(y + 118)
            }
            TrackerRow::Level {
                cost,
                remaining,
                reserve,
            } => {
                self.row_tile(y, 62, false);
                self.pill(20, y + 5, 106, HUD_LILAC, &format!("Level · {cost}g"));
                self.text(
                    137,
                    y + 5,
                    190,
                    18,
                    GOLD,
                    true,
                    &format!("{remaining} gold left"),
                );
                let note = if remaining >= reserve {
                    "You can still buy a minion.".into()
                } else {
                    format!("You’d need {}g more to buy a minion.", reserve - remaining)
                };
                self.text(20, y + 33, 312, 16, DIM, false, &note);
                Some(y + 62)
            }
            TrackerRow::Standing {
                place,
                hero,
                role,
                tier,
                hp,
                tribe,
                scout,
                age,
            } => {
                let color = match role.as_str() {
                    "You" => GOLD,
                    "Ally" => MINT,
                    "Next" => RED,
                    _ => DIM,
                };
                let h = self.text(370, 0, 222, 17, LIGHT, true, hero);
                self.row_tile(y, h + 36, false);
                self.center(12, y + 3, 39, 17, color, &format!("#{place}"));
                self.text(53, y + 3, 222, 17, LIGHT, true, hero);
                if !role.is_empty() {
                    self.pill(277, y + 2, 56, color, role);
                }
                self.pill(53, y + h + 6, 65, LIGHT, &format!("Tier {tier}"));
                self.pill(
                    124,
                    y + h + 6,
                    65,
                    if *hp <= 10 { RED } else { LIGHT },
                    &format!("♥ {hp}"),
                );
                if scout.is_some() {
                    self.pill(
                        196,
                        y + h + 6,
                        137,
                        if *age > 2 { GOLD } else { MINT },
                        &format!("{} ›", calm(tribe)),
                    );
                } else {
                    self.draw_text(
                        198,
                        y + h + 8,
                        137,
                        15,
                        DIM,
                        false,
                        &calm(tribe),
                        DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                }
                Some(y + h + 36)
            }
            TrackerRow::Text => None,
            _ => self.run_row(y, item),
        }
    }
    /// One cell of the resource strip. Only gold and low health stand out.
    pub(super) unsafe fn resource(&self, x: i32, y: i32, w: i32, label: &str, val: &str) {
        let low = label == "HP" && val.parse::<i32>().is_ok_and(|n| n <= 10);
        let color = match label {
            "HP" if low => RED,
            "GOLD" => GOLD,
            "FREE" => MINT,
            _ => LIGHT,
        };
        let name = match label {
            "HP" => "Health",
            "TURN" => "Turn",
            "TIER" => "Tier",
            "GOLD" => "Gold",
            "HAND" => "Hand",
            "LEVEL" => "Level",
            "FREE" => "Free",
            other => other,
        };
        if w >= 90 {
            let half = w * 55 / 100;
            self.draw_text(
                x,
                y + 7,
                half - 5,
                13,
                DIM,
                false,
                name,
                DT_RIGHT | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            self.line(x + half, y + 4, w - half, 17, color, val);
            return;
        }
        self.center(x, y + 4, w, 12, DIM, name);
        self.center(x, y + 18, w, 18, color, val);
    }
}
