//! Drawing primitives and information hierarchy for the click-through panels.
use super::*;
pub(super) const HEAD: i32 = 42;
pub(super) const NAV: i32 = 40;
pub(super) const TRACK_HEAD: i32 = 80;
pub(super) const HUD_LILAC: u32 = 0xffbcce;
pub(super) const HUD_SKY: u32 = 0xffce8d;
pub(super) const TILE: u32 = 0x33251f;
const VIOLET: u32 = 0x57362f;
pub(super) const TEAL: u32 = 0x393422;
const AMBER: u32 = 0x223445;
const BERRY: u32 = 0x35213e;
pub(super) fn tint(color: u32) -> u32 {
    match color {
        MINT => TEAL,
        GOLD => AMBER,
        RED => BERRY,
        HUD_LILAC => VIOLET,
        _ => BAR,
    }
}

impl Surface {
    pub(super) unsafe fn row_tile(&self, y: i32, h: i32, live: bool) {
        self.round(8, y, 336, h, 12, if live { TEAL } else { TILE });
    }
    pub(super) unsafe fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        let brush = CreateSolidBrush(c);
        let old = SelectObject(self.dc, brush);
        let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
        RoundRect(self.dc, x, y, x + w + 1, y + h + 1, 2 * r, 2 * r);
        SelectObject(self.dc, pen);
        SelectObject(self.dc, old);
        DeleteObject(brush);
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
    pub(super) unsafe fn advisor_header(&self, v: &View, s: &Settings, align: bool) {
        self.wash(0, HEAD, 0x492b29, BAR);
        self.fill(0, HEAD - 1, 378, 1, EDGE);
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
            DrawIconEx(
                self.dc,
                7,
                5,
                app_icon(32),
                32,
                32,
                0,
                null_mut(),
                DI_NORMAL,
            );
            self.text(44, 7, 74, 20, LIGHT, true, "BobAI");
            self.text(
                118,
                11,
                84,
                14,
                if v.in_combat { GOLD } else { MINT },
                true,
                if v.in_combat {
                    "COMBAT"
                } else if v.picking {
                    "CHOOSE"
                } else if v.plan.is_empty() {
                    "READY"
                } else {
                    "RECRUIT"
                },
            );
            self.round(207, 6, 86, 30, 9, VIOLET);
            self.center(
                207,
                10,
                86,
                16,
                HUD_LILAC,
                if s.focus { "Details" } else { "Focus" },
            );
        }
        self.center(300, 5, 40, 22, DIM, if s.compact { "+" } else { "−" });
        self.center(340, 5, 36, 22, DIM, "×");
    }
    pub(super) unsafe fn tracker_header(
        &self,
        tab: usize,
        index: usize,
        pages: &[Page],
        folded: bool,
        pin: Option<bool>,
    ) {
        self.wash(0, NAV, 0x462b29, BAR);
        self.center(0, 9, 22, 16, DIM, "⠿");
        for (i, name) in TABS.iter().enumerate() {
            let x = 22 + i as i32 * TAB_WIDTH;
            if i == tab {
                self.round(x, 5, TAB_WIDTH, 30, 9, GOLD);
            }
            self.center(
                x,
                10,
                TAB_WIDTH,
                14,
                if i == tab { BG } else { LIGHT },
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
                NAV + 5,
                66,
                if active { MINT } else { GOLD },
                if active { "Unpin" } else { "Pin" },
            );
        }
        if pages.len() > 1 {
            self.center(0, NAV, 32, 26, HUD_LILAC, "‹");
            self.center(320, NAV, 32, 26, HUD_LILAC, "›");
            self.pill(244, NAV + 5, 76, HUD_LILAC, "Browse ▾");
        }
        let title = pages.get(index).map_or(TABS[tab], |p| &p.title);
        if pin.is_some() {
            let size = if self.text(400, 0, 137, 16, GOLD, true, title) <= 22 {
                16
            } else {
                14
            };
            let h = self.text(400, 0, 137, size, GOLD, true, title);
            self.text(
                32,
                NAV + ((TRACK_HEAD - NAV - h) / 2).max(0),
                137,
                size,
                GOLD,
                true,
                title,
            );
        } else {
            self.draw_text(
                32,
                NAV + 7,
                if pages.len() > 1 { 209 } else { 292 },
                18,
                GOLD,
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
        let pic = s.images && self.art(images, &v.advice.art, 9, top, 55, 78);
        let x = if pic { 71 } else { 12 };
        let mut y = top + 2;
        let mut detail = v.advice.detail.as_str();
        let mut dx = x;
        // Separate only explicit slot and cost fields. Preserve free-form reasons.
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
            let label = if gold {
                format!("{} gold", part.trim_end_matches('g'))
            } else {
                part.to_owned()
            };
            let w = 16 + label.len() as i32 * 9;
            if dx + w > 365 {
                break;
            }
            self.pill(
                dx,
                y,
                w,
                if gold {
                    GOLD
                } else if slot {
                    HUD_LILAC
                } else {
                    HUD_SKY
                },
                &label,
            );
            dx += w + 6;
            detail = rest.trim();
        }
        if dx == x {
            self.pill(
                x,
                y,
                108,
                MINT,
                if v.picking { "PICK NOW" } else { "NEXT MOVE" },
            );
            dx += 114;
        }
        if s.focus && first.comparison.confidence == "Close call" && dx + 88 <= 363 {
            self.pill(dx, y, 88, HUD_SKY, "Close call");
        }
        y += 26;
        y += self.text(x, y, 366 - x, 21, LIGHT, true, &v.advice.name) + 1;
        if !detail.is_empty() {
            let left = if pic && y - top < 78 && detail.chars().count() < 74 {
                x
            } else {
                16
            };
            if left == 16 && pic {
                y = y.max(top + 80);
            }
            y += self.text(left, y, 366 - left, 16, DIM, false, detail) + 3;
        }
        if pic {
            y = y.max(top + 78);
        }
        if v.plan.len() > 1 {
            y += 3;
            self.fill(12, y, 354, 1, EDGE);
            y += 5;
            for (i, step) in v.plan.iter().enumerate().take(3).skip(1) {
                let start = y;
                self.round(12, y, 22, 22, 10, TEAL);
                self.center(12, y, 22, 15, MINT, &(i + 1).to_string());
                y += self.text(42, y, 324, 16, LIGHT, true, &step.text).max(22) + 3;
                steps.push((start, y, i));
            }
        }
        let cmp = &first.comparison;
        if cmp.choices.len() > 1 && (!s.focus || cmp.confidence == "Close call") {
            let alt = cmp.choices.get(1).map(|v| v.text.as_str()).unwrap_or("");
            let label = if s.focus {
                "Or start with"
            } else {
                cmp.confidence.as_str()
            };
            let h = self
                .text(390, 0, 226, 16, DIM, false, alt)
                .max(self.text(390, 0, 104, 15, GOLD, true, label))
                .max(23);
            self.round(12, y, 354, h + 7, 9, TILE);
            self.text(22, y + 3, 104, 15, GOLD, true, label);
            self.text(131, y + 3, 226, 16, DIM, false, alt);
            y += h + 8;
        }
        y
    }
    pub(super) unsafe fn fight_summary(&self, y: i32, fight: &bobai::view::FightSummary) -> i32 {
        let [w, t, l] = fight.odds;
        let title = self.text(16, y, 346, 18, LIGHT, true, fight.title);
        let y = y + title;
        let y = y + self.text(16, y, 346, 15, DIM, false, &fight.matchup) + 4;
        for (i, (label, n, color)) in [("Win", w, MINT), ("Tie", t, GOLD), ("Loss", l, RED)]
            .into_iter()
            .enumerate()
        {
            let x = 16 + 118 * i as i32;
            self.round(x, y, 110, 24, 7, tint(color));
            self.center(x, y + 1, 110, 16, color, &format!("{label} {n}%"));
        }
        y + 29
    }
    pub(super) unsafe fn odds(&self, y: i32, v: &View, odds: [i32; 3]) -> i32 {
        let [w, t, l] = odds;
        let mut x = 16;
        for (i, (label, n, color)) in [("WIN", w, MINT), ("TIE", t, GOLD), ("LOSS", l, RED)]
            .into_iter()
            .enumerate()
        {
            let dx = 16 + 118 * i as i32;
            self.round(dx, y, 110, 49, 9, tint(color));
            self.center(dx, y + 1, 110, 14, color, label);
            self.center(dx, y + 16, 110, 24, LIGHT, &format!("{n}%"));
            let len = if i == 2 { 362 - x } else { 346 * n / 100 };
            if len > 0 {
                self.fill(x, y + 53, len, 4, color);
            }
            x += len;
        }
        let mut end = y + 60;
        end += self.text(16, end, 346, 16, DIM, false, &v.matchup);
        end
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
                    ("GOLD", *gold, GOLD),
                    ("REFRESH", *refresh, HUD_LILAC),
                    ("FREE", *free, MINT),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = 8 + i as i32 * 114;
                    self.round(x, y, 108, 49, 9, tint(color));
                    self.center(x, y + 1, 108, 14, color, title);
                    let value = if title == "REFRESH" {
                        format!("{val}g")
                    } else {
                        val.to_string()
                    };
                    self.center(x, y + 17, 108, 22, LIGHT, &value);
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
                self.pill(53, y + h + 6, 65, HUD_LILAC, &format!("Tier {tier}"));
                self.pill(124, y + h + 6, 65, RED, &format!("♥ {hp}"));
                if scout.is_some() {
                    self.pill(
                        196,
                        y + h + 6,
                        137,
                        if *age > 2 { GOLD } else { MINT },
                        &format!(
                            "{} ›",
                            tribe
                                .replace("MECHANICAL", "MECH")
                                .replace("ABERRATION", "ABERR.")
                        ),
                    );
                } else {
                    self.draw_text(
                        198,
                        y + h + 8,
                        137,
                        15,
                        DIM,
                        false,
                        tribe,
                        DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                }
                Some(y + h + 36)
            }
            TrackerRow::Text => None,
            _ => self.run_row(y, item),
        }
    }
    pub(super) unsafe fn resource(&self, x: i32, y: i32, w: i32, label: &str, val: &str) {
        let (glyph, color) = match label {
            "HP" => ("♥", RED),
            "TURN" => ("◷", MINT),
            "TIER" => ("◆", HUD_LILAC),
            "GOLD" => ("●", GOLD),
            "HAND" => ("▤", HUD_SKY),
            "LEVEL" => ("↑", GOLD),
            "FREE" => ("↻", MINT),
            _ => ("✦", RED),
        };
        if w >= 90 {
            let split = if w < 105 { w / 2 } else { w * 55 / 100 };
            self.round(x + 2, y + 1, w - 4, 30, 8, tint(color));
            let tag = format!("{glyph} {label}");
            self.center(
                x + 2,
                y + 6,
                split,
                13,
                color,
                if w < 110 { label } else { &tag },
            );
            self.center(
                x + split,
                y + 4,
                w - split - 2,
                if val.len() > 4 { 15 } else { 17 },
                LIGHT,
                val,
            );
            return;
        }
        self.round(x + 2, y + 3, w - 4, 42, 9, tint(color));
        self.center(x + 1, y + 4, w - 2, 13, color, label);
        self.center(x + 2, y + 18, w - 4, 19, LIGHT, val);
    }
}
