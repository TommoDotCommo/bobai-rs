//! Drawing primitives and information hierarchy for the click-through panels.
use super::pieces::*;
use super::*;
use mechabob::{
    ink::{self, Glyph},
    mood::Mood,
};
pub(super) const HEAD: i32 = 42;
pub(super) const NAV: i32 = 40;
pub(super) const TRACK_HEAD: i32 = 80;
/// Height of the line about the average board, with the space above it.
pub(super) const PACE: i32 = 49;
/// Height of the line of resources above the advisor.
pub(super) const STRIP: i32 = 44;
pub(super) const HUD_LILAC: u32 = 0xf4b8d0;
/// Second to gold: support cards, and calls that could go either way.
pub(super) const HUD_SILVER: u32 = 0xecdcd0;
/// A quiet tone for small pictures.
pub(super) const ASH: u32 = 0xacb8cc;
/// Raised above the panel: buttons and the active tab.
pub(super) const RAISED: u32 = 0x503729;
const VIOLET: u32 = 0x542c3a;
const TEAL: u32 = 0x3c3e1f;
/// Behind whatever MechaBob points at.
pub(super) const DEEP: u32 = 0x56381a;
const AMBER: u32 = 0x283042;
const BERRY: u32 = 0x342148;
const SLATE: u32 = 0x5a4434;
/// The colours behind a pill or a chip.
pub(super) fn tint(color: u32) -> u32 {
    match color {
        MINT => TEAL,
        SPARK => DEEP,
        GOLD => AMBER,
        RED => BERRY,
        HUD_LILAC => VIOLET,
        HUD_SILVER => SLATE,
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
    /// Lamplight from above that fades into the panel.
    pub(super) unsafe fn lamp(&self, h: i32) {
        self.fade(0, h, 0x523727, BG);
    }
    /// A thin line across the panel.
    pub(super) unsafe fn rule(&self, y: i32) {
        self.fill(16, y, 346, 1, EDGE);
    }
    /// The place of a step, as it stands on the table.
    unsafe fn number(&self, cx: f32, cy: f32, n: usize) {
        self.soft((cx, cy), (13., 13.), |ink, c, k| {
            ink.disc(c, 10. * k, 0x24344f, 1.);
            ink.band(c, (10. * k, 10. * k), 1.5 * k, Metal::Gold.shades());
        });
        self.title(
            cx as i32 - 10,
            cy as i32,
            20,
            14,
            IVORY,
            &n.to_string(),
            DT_CENTER,
        );
    }
    /// Health on its gem. Glows when the next loss can be the last.
    pub(super) unsafe fn life(&self, cx: f32, cy: f32, r: f32, hp: i32) {
        if hp <= 10 {
            self.soft((cx, cy), (r + 13., r + 13.), |ink, c, k| {
                ink.ring(c, (r * k, r * k), 2. * k, 4. * k, ink::LOSE);
            });
        }
        self.piece(Piece::Health, cx, cy, r, &hp.to_string());
    }
    /// A board as portraits with Attack and Health below. Returns its height.
    pub(super) unsafe fn lineup(
        &self,
        images: &mut Images,
        (x, y, step): (i32, i32, i32),
        r: f32,
        board: &[Card],
    ) -> i32 {
        let gem = r * 0.44;
        for (i, c) in board.iter().take(7).enumerate() {
            let cx = x as f32 + step as f32 * (i as f32 + 0.5);
            let cy = y as f32 + r * 1.22 + 2.;
            self.medal(images, &c.card_id, (cx, cy), r, Metal::of(c.golden), None);
            let low = cy + r * 1.22 - gem * 0.2;
            let side = (step as f32 / 4.).min(r * 0.62);
            self.piece(Piece::Attack, cx - side, low, gem, &brief(c.attack));
            self.piece(Piece::Health, cx + side, low, gem, &brief(c.health));
        }
        (r * 2.44 + gem * 1.2) as i32 + 7
    }
    /// Turn, tier, health and money as the pieces they are in the game.
    pub(super) unsafe fn strip(&self, counters: &[(&'static str, String)]) {
        let mid = STRIP as f32 / 2.;
        let line = STRIP / 2;
        // Draws a cell when it has a place, and says how wide it is.
        let cell = |label: &str, value: &str, x: Option<f32>| -> f32 {
            let icon = |glyph, size: i32, color| {
                if let Some(x) = x {
                    self.glyph(glyph, x as i32, line - size / 2, size, color);
                }
            };
            let text = |dx: i32, size: i32, color| {
                if let Some(x) = x {
                    let top = line - size * 7 / 10;
                    self.line(x as i32 + dx, top, 90, size, color, value);
                }
                (dx + self.width_of(value, size)) as f32
            };
            match label {
                "TIER" => {
                    if let Some(x) = x {
                        self.piece(Piece::Tier, x + 13., mid, 13., value);
                    }
                    26.
                }
                "HP" => {
                    if let Some(x) = x {
                        self.life(x + 14., mid, 14., value.parse().unwrap_or(99));
                    }
                    28.
                }
                "GOLD" => {
                    if let Some(x) = x {
                        self.piece(Piece::Gold, x + 13.5, mid, 13.5, value);
                    }
                    27.
                }
                "HAND" => {
                    let cards = value.split('/').next().and_then(|n| n.parse().ok());
                    let full = cards.is_some_and(|n: i32| n >= 9);
                    icon(Glyph::Hand, 21, if full { ink::LOSE } else { ASH });
                    text(25, 16, if full { RED } else { LIGHT })
                }
                // The way up costs money: an arrow and a coin.
                "LEVEL" => {
                    icon(Glyph::Up, 18, ASH);
                    if let Some(x) = x {
                        let cost = value.trim_end_matches('g');
                        self.piece(Piece::Gold, x + 31., mid, 10., cost);
                    }
                    41.
                }
                "FREE" => {
                    icon(Glyph::Refresh, 19, ink::WON);
                    text(23, 16, MINT)
                }
                _ => text(0, 14, RED),
            }
        };
        let turn = counters.iter().find(|c| c.0 == "TURN");
        let turn = turn.map_or(String::new(), |(_, n)| format!("Turn {n}"));
        self.title(16, line, 120, 23, IVORY, &turn, DT_LEFT);
        let rest = || counters.iter().filter(|c| c.0 != "TURN");
        let all: f32 = rest().map(|(label, value)| cell(label, value, None)).sum();
        let start = 30 + self.title_width(&turn, 23);
        let gaps = (rest().count() as f32 - 1.).max(1.);
        let gap = ((362. - start as f32 - all) / gaps).clamp(3., 22.);
        let mut x = 362. - all - gap * gaps;
        for (label, value) in rest() {
            x += cell(label, value, Some(x)) + gap;
        }
    }
    /// Rows are parted by a thin line. Only a card within reach gets a ground.
    pub(super) unsafe fn row_tile(&self, y: i32, h: i32, live: bool) {
        if live {
            self.round(8, y, 336, h, 9, DEEP);
        } else {
            self.fill(16, y + h + 1, 320, 1, EDGE);
        }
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
        flag: Option<bool>,
    ) {
        self.lamp(HEAD);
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
            let over = v.context.is_empty() && v.story.is_some();
            let mood = match &v.story {
                Some(story) if over => Mood::about(story.good()),
                _ if v.in_combat => Mood::odds(v.odds),
                _ if quiet => Mood::Think,
                _ => Mood::Ready,
            };
            self.face(mood, (25., 22.), 15.5);
            let (title, color) = if let Some(notice) = notice {
                (notice, SPARK)
            } else if v.in_combat {
                ("Combat", GOLD)
            } else if over {
                ("Last game", IVORY)
            } else if quiet {
                ("Your turn", IVORY)
            } else if v.ready() && !v.rivals.is_empty() {
                ("Next fight", IVORY)
            } else if v.picking {
                ("Choose", SPARK)
            } else if v.plan.is_empty() {
                ("MechaBob", IVORY)
            } else {
                ("Your move", IVORY)
            };
            // The flag makes room for a word after a shortcut.
            let flag = flag.filter(|_| notice.is_none());
            let wide = if flag.is_some() { 124 } else { 154 };
            let size = if title.len() > 15 { 18 } else { 21 };
            self.title(49, 21, wide, size, color, title, DT_LEFT);
            if let Some(on) = flag {
                let tone = if on { ink::RARE } else { ASH };
                self.glyph(Glyph::Flag, 178, 11, 20, tone);
            }
            self.round(207, 7, 86, 28, 8, EDGE);
            self.round(208, 8, 84, 26, 7, RAISED);
            self.center(
                207,
                11,
                86,
                14,
                IVORY,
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
        self.lamp(NAV);
        self.center(0, 9, 22, 16, DIM, "⠿");
        for (i, name) in TABS.iter().enumerate() {
            let x = 22 + i as i32 * TAB_WIDTH;
            let active = i == tab;
            self.center(x, 9, TAB_WIDTH, 14, if active { IVORY } else { DIM }, name);
            if active {
                self.round(x + 10, 33, TAB_WIDTH - 20, 3, 1, GOLD);
            }
        }
        self.center(328, 5, 24, 20, LIGHT, if folded { "+" } else { "−" });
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
                if active { LIGHT } else { GOLD },
                if active { "Unpin" } else { "Pin" },
            );
        }
        if pages.len() > 1 {
            self.center(0, NAV - 1, 32, 26, DIM, "‹");
            self.center(320, NAV - 1, 32, 26, DIM, "›");
            self.pill(244, NAV + 7, 76, LIGHT, "Browse ▾");
        }
        let title = &calm(pages.get(index).map_or(TABS[tab], |p| &p.title));
        let x = if pages.len() > 1 { 32 } else { 16 };
        let width = match (pin.is_some(), pages.len() > 1) {
            (true, _) => 169 - x,
            (_, true) => 209,
            _ => 320,
        };
        let size = if self.title_width(title, 20) > width {
            16
        } else {
            20
        };
        self.title(x, NAV + 20, width, size, IVORY, title, DT_LEFT);
        self.fill(16, TRACK_HEAD - 1, 320, 1, EDGE);
    }
    /// The next move large, with what comes after it below.
    pub(super) unsafe fn advice(
        &self,
        v: &View,
        s: &Settings,
        images: &mut Images,
        top: i32,
        steps: &mut Vec<(i32, i32, usize)>,
    ) -> i32 {
        if s.compact || v.in_combat || v.plan.is_empty() {
            return top + self.title_block(16, top, 346, 21, IVORY, &v.advice.name) + 4;
        }
        let first = &v.plan[0];
        let (action, name) = verb(&v.advice.name).unwrap_or(("", &v.advice.name));
        // Separate only explicit slot and cost fields. Preserve free-form reasons.
        let mut detail = v.advice.detail.as_str();
        let (mut facts, mut cost, mut price) = (vec![], None, None);
        for _ in 0..3 {
            let (part, rest) = detail.split_once('·').unwrap_or((detail, ""));
            let part = part.trim();
            let slot = part.split_once(' ').is_some_and(|(k, n)| {
                matches!(k, "Shop" | "Board" | "Hand" | "Offer") && n.parse::<usize>().is_ok()
            });
            let gold = part.strip_suffix('g').filter(|n| n.parse::<i32>().is_ok());
            let stats = part
                .split_once('/')
                .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok());
            if !slot && gold.is_none() && !stats {
                break;
            }
            match gold {
                Some("0") => {}
                Some(n) => cost = Some(n),
                None => facts.push(part),
            }
            detail = rest.trim();
        }
        // An effect target arrives as "0g → board 4".
        let target = detail
            .split_once("→ board ")
            .filter(|(cost, _)| cost.trim().ends_with('g'))
            .map(|(_, slot)| slot);
        let (name, target) = match (target, name.split_once(" → ")) {
            (Some(slot), Some((card, on))) => (card, Some(format!("On {on}, board {slot}"))),
            (Some(slot), None) => (name, Some(format!("On board slot {slot}"))),
            _ => (name, None),
        };
        let detail = target.as_deref().unwrap_or(detail);
        let then = if mechabob::cues::implied(&v.plan, 1.min(v.plan.len() - 1)) {
            if detail.is_empty() {
                "Then play it".to_owned()
            } else {
                format!("{detail} · then play it")
            }
        } else {
            detail.to_owned()
        };
        // The one loud thing on the panel is what to do next.
        const TALL: i32 = 90;
        let at = (50., top as f32 + 45.);
        let card = &v.advice.art;
        let pic = if s.images && images.knows(card) {
            self.medal(images, card, at, 30., Metal::Iron, Some(ink::GO));
            true
        } else if let Some(sign) = sign(first.kind) {
            self.knob(at, 28., sign, Some(ink::GO));
            true
        } else {
            false
        };
        let x = if pic { 98 } else { 16 };
        let width = 364 - x;
        let close = first.comparison.confidence == "Close call" && s.focus;
        // A move without a card is one title, with its price behind it.
        let beside = x + self.title_width(name, 23) + 9;
        if let Some(n) = cost.filter(|_| action.is_empty() && beside + 22 <= 364) {
            price = Some((beside as f32 + 11., n));
            cost = None;
        }
        let row = !action.is_empty() || !facts.is_empty() || cost.is_some() || close;
        let probe = |size, bold, t: &str| self.text(500, 0, width, size, LIGHT, bold, t);
        let name_h = if action.is_empty() {
            self.title_block(500, 0, width, 23, SPARK, name)
        } else {
            probe(20, true, name)
        };
        let then_h = probe(15, false, &then);
        let tall = name_h + then_h + if row { 30 } else { 0 };
        let mut y = top
            + 2
            + if pic {
                ((TALL - 4 - tall) / 2).max(0)
            } else {
                0
            };
        if action.is_empty() {
            if let Some((cx, n)) = price {
                self.piece(Piece::Gold, cx, y as f32 + 14., 10., n);
            }
            y += self.title_block(x, y, width, 23, SPARK, name) + 2;
        }
        if row {
            let mid = y + 14;
            let mut dx = x;
            if !action.is_empty() {
                self.title(x, mid, width, 25, SPARK, action, DT_LEFT);
                dx += self.title_width(action, 25) + 11;
            }
            for fact in facts {
                let w = self.width_of(fact, 15);
                if dx + w > 364 {
                    break;
                }
                self.line(dx, mid - 10, w + 4, 15, LIGHT, fact);
                dx += w + 11;
            }
            if let Some(n) = cost.filter(|_| dx + 24 <= 364) {
                self.piece(Piece::Gold, dx as f32 + 11., mid as f32, 10., n);
                dx += 30;
            }
            if close && dx + 74 <= 364 {
                self.draw_text(
                    288,
                    mid - 10,
                    76,
                    14,
                    HUD_SILVER,
                    true,
                    "Close call",
                    DT_RIGHT,
                );
            }
            y += 30;
        }
        if !action.is_empty() {
            y += self.text(x, y, width, 20, LIGHT, true, name);
        }
        if !then.is_empty() {
            y += self.text(x, y + 1, width, 15, DIM, false, &then) + 3;
        }
        if pic {
            y = y.max(top + TALL);
        }
        // The same numbers as on the table.
        let later: Vec<_> = mechabob::cues::steps(&v.plan).enumerate().skip(1).collect();
        if !later.is_empty() {
            y += 4;
            self.rule(y);
            y += 5;
        }
        for (n, i) in later {
            let start = y;
            let step = &v.plan[i];
            let (word, rest) = verb(&step.text).unwrap_or(("", &step.text));
            let art = v.plan_art.get(i).map_or("", String::as_str);
            let mid = y as f32 + 16.;
            self.number(25., mid, n + 1);
            let x = if s.images && images.knows(art) {
                self.medal(images, art, (53., mid), 11.5, Metal::Iron, None);
                74
            } else if let Some(sign) = sign(step.kind) {
                self.knob((53., mid), 11.5, sign, None);
                74
            } else {
                44
            };
            let lead = match word {
                "" => 0,
                word => self.width_of(word, 16) + 5,
            };
            if self.width_of(rest, 16) + lead <= 364 - x {
                self.line(x, y + 5, 364 - x, 16, SPARK, word);
                self.line(x + lead, y + 5, 364 - x - lead, 16, LIGHT, rest);
                y += 33;
            } else {
                let h = self.text(x, y + 1, 364 - x, 15, LIGHT, true, &step.text);
                y += (h + 6).max(33);
            }
            steps.push((start, y, i));
        }
        let cmp = &first.comparison;
        let alt = cmp.choices.get(1).map_or("", |v| v.text.as_str());
        // The runner-up is often simply the next step. Say it once.
        let next = mechabob::cues::steps(&v.plan)
            .skip(1)
            .any(|i| v.plan[i].text == alt);
        if !alt.is_empty() && (!s.focus || close && !next) {
            let label = if s.focus {
                "Or start with"
            } else {
                cmp.confidence.as_str()
            };
            let lead = self.width_of(label, 15) + 9;
            self.rule(y + 2);
            self.line(16, y + 8, lead, 15, DIM, label);
            y += 14
                + self
                    .text(16 + lead, y + 8, 348 - lead, 15, LIGHT, true, alt)
                    .max(20);
        }
        y
    }
    /// One line about looking ahead. It keeps its place while it thinks, so the
    /// panel does not jump when the answer arrives.
    pub(super) unsafe fn second(
        &self,
        y: i32,
        second: &Second,
        brief: bool,
        images: Option<&mut Images>,
    ) -> i32 {
        let (text, color, tone) = match second {
            Second::Other { action, art, gain } => {
                let why = match gain {
                    Some(n) => format!("Looking ahead · board +{n}%"),
                    None => "Looking ahead".into(),
                };
                if brief {
                    return y + 6 + self.text(16, y + 2, 346, 16, SPARK, true, &action.text);
                }
                self.rule(y + 2);
                let h = self.text(500, 0, 314, 16, LIGHT, true, &action.text);
                let mid = y + 8 + (h + 18) / 2;
                let shown = images.is_some_and(|images| {
                    images.face(art).is_some()
                        && self.medal(images, art, (30., mid as f32), 14., Metal::Silver, None)
                });
                if !shown {
                    self.glyph(Glyph::Eye, 18, mid - 12, 24, ink::GO);
                }
                self.line(52, y + 7, 312, 13, SPARK, &why);
                self.text(52, y + 24, 314, 16, LIGHT, true, &action.text);
                return y + h + 32;
            }
            _ if brief => return y,
            Second::Thinking => ("Looking ahead…".to_owned(), DIM, ASH),
            Second::Same => ("Looking ahead agrees".to_owned(), SPARK, ink::GO),
            Second::Close => ("Looking ahead finds nothing better".to_owned(), DIM, ASH),
            Second::Unsure(card) => (format!("Cannot look ahead with {card}"), DIM, ASH),
        };
        self.rule(y + 3);
        self.glyph(Glyph::Eye, 16, y + 10, 18, tone);
        let style = DT_SINGLELINE | DT_END_ELLIPSIS;
        self.draw_text(42, y + 9, 322, 14, color, false, &text, style);
        y + 33
    }
    /// Something worth remembering, on paper. Returns where the next thing goes.
    pub(super) unsafe fn reminder(&self, y: i32, text: &str) -> i32 {
        let h = self.text(500, 0, 306, 16, LIGHT, true, text).max(20);
        self.paper(10, y + 2, 358, h + 14);
        self.glyph(Glyph::Note, 19, y + 2 + (h + 14 - 20) / 2, 20, 0x8a5a2a);
        self.text(48, y + 8, 306, 16, PEN, true, text);
        y + h + 24
    }
    /// The panel while the player thinks alone. One line, nothing to solve.
    pub(super) unsafe fn quiet(&self, y: i32, assist: mechabob::moment::Assist) -> i32 {
        use mechabob::moment::Assist;
        let text = match assist {
            Assist::Late => "MechaBob speaks up before the shop closes.",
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
        let mut y = top;
        let both = v.rivals.len() > 1;
        for (i, r) in v.rivals.iter().enumerate() {
            if i > 0 {
                self.rule(y + 2);
                y += 7;
            }
            // A face is known before its name is read.
            let x = if let Some(images) = images.as_deref_mut() {
                let spot = (37., y as f32 + 27.);
                self.medal(images, &r.card_id, spot, 20.5, Metal::Gold, None);
                68
            } else {
                16
            };
            let mid = y as f32 + 16.;
            self.piece(Piece::Tier, 318., mid, 11.5, &r.tier.to_string());
            self.life(348., mid, 12.5, r.hp);
            let size = if self.title_width(&r.hero, 20) > 300 - x {
                16
            } else {
                20
            };
            self.title(x, y + 16, 300 - x, size, IVORY, &r.hero, DT_LEFT);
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
            self.line(x, y + 32, used + 4, 14, DIM, &lead);
            // An old board is the one thing here that can mislead.
            let old = r.stale() && r.age.is_some();
            let tone = if old { GOLD } else { DIM };
            self.line(x + used, y + 32, 364 - x - used, 14, tone, &r.seen());
            y += 56;
            if r.board.is_empty() {
                continue;
            }
            let n = r.board.len().min(7) as i32;
            if let Some(images) = images.as_deref_mut() {
                y += self.lineup(images, (14, y, (350 / n).min(56)), 21., &r.board);
                continue;
            }
            for (n, c) in r.board.iter().take(7).enumerate() {
                let x = 11 + n as i32 * 50;
                let tone = if c.golden { GOLD } else { LIGHT };
                let stats = format!("{}/{}", brief(c.attack), brief(c.health));
                self.center(x, y, 56, 13, tone, &stats);
            }
            y += 22;
        }
        y
    }
    /// The finished game: place, every fight, what turned it and what to try.
    pub(super) unsafe fn story(&self, top: i32, story: &mechabob::story::Story) -> i32 {
        let mut y = top + 2;
        let color = match story.place {
            1 => GOLD,
            _ if story.good() => MINT,
            _ => IVORY,
        };
        let head = story.headline();
        self.title(16, y + 21, 130, 46, color, &head, DT_LEFT);
        let x = 16 + self.title_width(&head, 46) + 15;
        self.title(x, y + 11, 364 - x, 20, IVORY, &story.hero, DT_LEFT);
        let build = if story.build.is_empty() {
            format!("{} turns", story.turn)
        } else {
            format!("{} · {} turns", story.build, story.turn)
        };
        let style = DT_SINGLELINE | DT_END_ELLIPSIS;
        self.draw_text(x, y + 25, 364 - x, 14, DIM, false, &build, style);
        y += 52;
        if story.beats.len() > 1 {
            const H: i32 = 66;
            self.rule(y);
            self.line(16, y + 6, 150, 13, DIM, "Chance to win");
            for (x, word, color, solid) in [
                (266, "Won", ink::WON, true),
                (318, "Lost", ink::LOSE, false),
            ] {
                self.dot(x, y + 16, 4., color, solid);
                self.line(x + 9, y + 6, 40, 13, DIM, word);
            }
            y += 20;
            let n = story.beats.len() as i32 - 1;
            let at = |i: usize| 26 + 326 * i as i32 / n;
            // Height is the chance the boards gave you. The mark is the result.
            let level = |win: i32| y + 10 + H - H * win / 100;
            self.fill(16, level(50), 346, 1, EDGE);
            let points: Vec<(i32, i32)> = story
                .beats
                .iter()
                .enumerate()
                .filter_map(|(i, b)| Some((at(i), level(b.win?))))
                .collect();
            self.path(&points, 0x3a6896);
            let turned = story.at;
            for (i, b) in story.beats.iter().enumerate() {
                let (x, y0) = (at(i), level(b.win.unwrap_or(50)));
                match b.won {
                    Some(true) => self.dot(x, y0, 5.5, ink::WON, true),
                    Some(false) => self.dot(x, y0, 5.5, ink::LOSE, false),
                    None => self.dot(x, y0, 3., ASH, true),
                }
                let near = turned.is_some_and(|t| (t - b.turn).abs() == 1);
                if (i == 0 || i as i32 == n) && !near || turned == Some(b.turn) {
                    let tone = if turned == Some(b.turn) { IVORY } else { DIM };
                    self.center(x - 20, y + H + 14, 40, 13, tone, &b.turn.to_string());
                }
            }
            y += H + 40;
        }
        if let Some(turning) = &story.turning {
            y += self.text(16, y, 346, 15, LIGHT, true, turning) + 6;
        }
        if let Some(lesson) = &story.lesson {
            y = self.reminder(y, &format!("Next time: {lesson}"));
        }
        y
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
    /// A quiet number under its name. Only the value carries colour.
    pub(super) unsafe fn stat(&self, x: i32, y: i32, w: i32, label: &str, value: &str, color: u32) {
        self.center(x, y + 3, w, 13, DIM, label);
        let color = if color == LIGHT { IVORY } else { color };
        self.title(x, y + 34, w, 25, color, value, DT_CENTER);
    }
    pub(super) unsafe fn fight_summary(&self, y: i32, fight: &mechabob::view::FightSummary) -> i32 {
        let [w, t, l] = fight.odds;
        let y = y + self.title_block(16, y, 346, 19, IVORY, fight.title);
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
    pub(super) unsafe fn pace(&self, y: i32, p: &mechabob::pace::Pace, done: bool) -> i32 {
        use mechabob::pace::Standing;
        let color = match p.standing() {
            _ if !done => DIM,
            Standing::Ahead => MINT,
            Standing::Usual => LIGHT,
            Standing::Behind => RED,
        };
        let own = brief(p.stats.min(i64::from(i32::MAX)) as i32);
        self.line(16, y + 1, 60, 15, DIM, "Board");
        let x = 16 + self.width_of("Board", 15) + 7;
        self.title(x, y + 12, 80, 21, IVORY, &own, DT_LEFT);
        if done {
            let x = x + self.title_width(&own, 21) + 9;
            self.line(x, y + 1, 196 - x, 15, color, p.standing().name());
        }
        self.draw_text(
            190,
            y + 1,
            172,
            15,
            DIM,
            false,
            &format!("Average on turn {}: {}", p.turn, brief(p.average)),
            DT_RIGHT | DT_SINGLELINE,
        );
        let y = y + 27;
        self.round(16, y, 346, 6, 3, RAISED);
        let w = 346 * p.fill() / 100;
        if w >= 6 {
            self.round(16, y, w, 6, 3, color);
        }
        self.fill(188, y - 3, 2, 12, GOLD);
        y + 16
    }
    pub(super) unsafe fn odds(&self, y: i32, note: &str, odds: [i32; 3]) -> i32 {
        let [w, t, l] = odds;
        for (side, label, n, color) in [
            (DT_LEFT, "Win", w, MINT),
            (DT_CENTER, "Tie", t, DIM),
            (DT_RIGHT, "Loss", l, RED),
        ] {
            let size = if side == DT_CENTER { 20 } else { 29 };
            let value = format!("{n}%");
            let word = self.width_of(label, 14);
            let all = self.title_width(&value, size) + 7 + word;
            let x = match side {
                DT_LEFT => 16,
                DT_CENTER => 189 - all / 2,
                _ => 362 - all,
            };
            // The word stands on the outside, so the numbers face each other.
            let (number, name) = if side == DT_RIGHT {
                (x + word + 7, x)
            } else {
                (x, x + all - word)
            };
            self.title(number, y + 16, 120, size, color, &value, DT_LEFT);
            self.line(name, y + 8, word + 4, 14, DIM, label);
        }
        self.bar(y + 34, odds);
        y + 49 + self.text(16, y + 49, 346, 15, DIM, false, note)
    }
    /// Win, tie and loss as one bar that adds up to the whole width.
    unsafe fn bar(&self, y: i32, [w, t, _]: [i32; 3]) {
        self.round(16, y, 346, 8, 4, RED);
        let tie = 346 * (w + t) / 100;
        if t > 0 && tie >= 8 {
            self.round(16, y, tie, 8, 4, 0x988270);
        }
        let win = 346 * w / 100;
        if win >= 8 {
            self.round(16, y, win, 8, 4, MINT);
        }
    }
    pub(super) unsafe fn special_row(
        &self,
        top: i32,
        item: &TrackerRow,
        (art, images): (&str, Option<&mut Images>),
    ) -> Option<i32> {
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
                    ("Gold", gold.to_string(), GOLD),
                    ("Refresh costs", refresh.to_string(), LIGHT),
                    (
                        "Free refreshes",
                        free.to_string(),
                        if *free > 0 { MINT } else { LIGHT },
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    self.stat(8 + i as i32 * 114, y, 108, title, &val, color);
                }
                let y = y + 58;
                self.fill(16, y, 320, 1, EDGE);
                self.knob((36., y as f32 + 26.), 15., REFRESH, None);
                let many = if *rolls == 1 { "" } else { "es" };
                let line = match rolls {
                    0 => "No refresh to spare".to_owned(),
                    _ => format!("{rolls} refresh{many}, then a minion"),
                };
                self.text(62, y + 6, 274, 16, LIGHT, true, &line);
                let note = if gold < reserve {
                    format!("You need {}g more for a minion.", reserve - gold)
                } else if *rolls == 0 {
                    "Refresh and you can’t afford a minion.".into()
                } else if *free > 0 {
                    format!("Keeps {reserve}g. Counts {free} free, no sales.")
                } else {
                    format!("Keeps {reserve}g. Assumes no sales or discounts.")
                };
                self.text(62, y + 27, 274, 15, DIM, false, &note);
                Some(y + 52)
            }
            TrackerRow::Level {
                cost,
                remaining,
                reserve,
            } => {
                self.fill(16, y, 320, 1, EDGE);
                self.knob((36., y as f32 + 26.), 15., UPGRADE, None);
                let line = format!("Upgrade for {cost}g, {remaining} gold left");
                self.text(62, y + 6, 274, 16, LIGHT, true, &line);
                let note = if remaining >= reserve {
                    "You can still buy a minion.".into()
                } else {
                    format!("You’d need {}g more to buy a minion.", reserve - remaining)
                };
                self.text(62, y + 27, 274, 15, DIM, false, &note);
                Some(y + 52)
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
                    "Ally" => HUD_LILAC,
                    "Next" => RED,
                    _ => DIM,
                };
                let mid = y + 24;
                self.title(6, mid, 34, 23, color, &place.to_string(), DT_CENTER);
                let x = if let Some(images) = images.filter(|images| images.knows(art)) {
                    let light = (role == "Next").then_some(ink::LOSE);
                    let metal = Metal::of(role == "You");
                    self.medal(images, art, (59., mid as f32), 16.5, metal, light);
                    86
                } else {
                    46
                };
                let end = 268;
                let word = match self.width_of(role, 13) {
                    0 => 0,
                    w => w + 8,
                };
                let size = if self.width_of(hero, 16) > end - x - word {
                    14
                } else {
                    16
                };
                let name = self.width_of(hero, size).min(end - x - word);
                self.line(x, mid - 21, name + 2, size, LIGHT, hero);
                self.line(x + name + 8, mid - 19, 60, 13, color, role);
                // Words in colour open the last board they showed.
                let (tone, open) = match scout {
                    Some(_) if *age > 2 => (GOLD, " ›"),
                    Some(_) => (HUD_SILVER, " ›"),
                    None => (DIM, ""),
                };
                // "T7" is a turn here, but a tier everywhere else.
                let tribe = calm(tribe).replace(" · T", ", turn ") + open;
                self.line(x, mid + 1, end - x, 14, tone, &tribe);
                self.piece(Piece::Tier, 288., mid as f32, 11.5, &tier.to_string());
                self.life(320., mid as f32, 12.5, *hp);
                self.fill(16, y + 50, 320, 1, EDGE);
                Some(y + 49)
            }
            TrackerRow::Text => None,
            _ => self.run_row(y, item),
        }
    }
}
