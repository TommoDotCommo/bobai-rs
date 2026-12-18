//! The library expands the existing interactive header. The playfield stays
//! click-through as soon as a page is chosen.
use super::*;

#[derive(Default)]
pub(super) struct Browser {
    pub open: bool,
    tier: usize,
    offset: usize,
    capacity: usize,
    choices: Vec<usize>,
    tiers: Vec<usize>,
    footer: i32,
    runs: bool,
}
fn tier(page: &Page) -> usize {
    page.title
        .strip_prefix("Tier ")
        .and_then(|s| s.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}
impl Browser {
    pub fn toggle(&mut self, tab: usize, index: usize, pages: &[Page]) {
        self.open = !self.open;
        if self.open {
            self.tier = if tab == 2 {
                pages.get(index).map_or(1, tier)
            } else {
                0
            };
            self.offset = 0;
        }
    }
    pub fn step(&mut self, direction: i32) {
        let size = self.capacity.max(1);
        let pages = self.choices.len().div_ceil(size).max(1);
        self.offset =
            ((self.offset / size) as i32 + direction).rem_euclid(pages as i32) as usize * size;
    }
    pub fn click(&mut self, x: i32, y: i32) -> Option<usize> {
        if y >= self.footer {
            self.step(if x < 176 { -1 } else { 1 });
            return None;
        }
        let mut top = TRACK_HEAD;
        if !self.tiers.is_empty() {
            if y < top + 42 {
                if let Some(&t) = self
                    .tiers
                    .get((x / (352 / self.tiers.len() as i32)) as usize)
                {
                    self.tier = t;
                    self.offset = 0;
                }
                return None;
            }
            top += 42;
        }
        let i = self.offset
            + if self.runs {
                ((y - top) / 56) as usize
            } else {
                ((y - top) / 66 * 2 + x / 176) as usize
            };
        let index = *self.choices.get(i)?;
        self.open = false;
        Some(index)
    }
    pub unsafe fn draw(
        &mut self,
        s: &Surface,
        tab: usize,
        index: usize,
        pages: &[Page],
        available: i32,
        mut images: Option<&mut Images>,
    ) -> i32 {
        self.tiers.clear();
        self.runs = tab == 5;
        if self.runs {
            self.choices = (0..pages.len()).collect();
            let n = ((available - TRACK_HEAD) / 56).clamp(1, 9) as usize;
            self.capacity = if n < pages.len() {
                n.saturating_sub(1).max(1)
            } else {
                n
            };
            if self.offset >= pages.len() {
                self.offset = 0;
            }
            let mut y = TRACK_HEAD;
            for (i, p) in pages
                .iter()
                .enumerate()
                .skip(self.offset)
                .take(self.capacity)
            {
                s.run_choice(y, p, index == i);
                y += 56;
            }
            self.footer = y;
            if self.capacity < pages.len() {
                s.center(0, y + 6, 176, 16, MINT, "‹ Previous");
                s.center(176, y + 6, 176, 16, MINT, "Next ›");
                y += 36;
            }
            return y;
        }
        let mut y = TRACK_HEAD;
        if tab == 2 {
            self.tiers = pages.iter().map(tier).collect();
            self.tiers.sort_unstable();
            self.tiers.dedup();
            let w = 352 / self.tiers.len().max(1) as i32;
            for (i, &t) in self.tiers.iter().enumerate() {
                let x = i as i32 * w;
                let active = self.tier == t;
                s.round(
                    x + 3,
                    y + 4,
                    w - 6,
                    31,
                    8,
                    if active { HUD_LILAC } else { TILE },
                );
                s.center(
                    x + 3,
                    y + 8,
                    w - 6,
                    16,
                    if active { BG } else { LIGHT },
                    &format!("T{t}"),
                );
            }
            y += 42;
        }
        self.choices = pages
            .iter()
            .enumerate()
            .filter(|(_, p)| tab != 2 || tier(p) == self.tier)
            .map(|(i, _)| i)
            .collect();
        self.capacity = ((available - y - 40) / 66).clamp(1, 6) as usize * 2;
        if self.offset >= self.choices.len() {
            self.offset = 0
        }
        let list = &self.choices[self.offset..self.choices.len().min(self.offset + self.capacity)];
        for (i, &idx) in list.iter().enumerate() {
            let p = &pages[idx];
            let x = 5 + (i % 2) as i32 * 176;
            let top = y + (i / 2) as i32 * 66;
            let active = idx == index;
            s.round(x, top + 3, 166, 60, 10, if active { TEAL } else { TILE });
            let title = if tab == 2 {
                p.title.split(" · ").nth(1).unwrap_or(&p.title)
            } else {
                &p.title
            };
            let subtitle = if tab == 2 {
                p.rows
                    .first()
                    .map(|r| r.name.split(" · ").next().unwrap_or(""))
                    .unwrap_or("")
                    .to_string()
            } else if tab == 3 {
                p.rows
                    .iter()
                    .find(|r| !r.art.is_empty())
                    .map_or_else(|| "Strategy".to_string(), |r| r.name.clone())
            } else {
                format!("{} entries", p.rows.len())
            };
            let accent = if active {
                MINT
            } else if tab == 3 {
                GOLD
            } else {
                HUD_LILAC
            };
            s.fill(x + 2, top + 15, 3, 35, accent);
            let art = if matches!(tab, 2 | 3)
                && let Some(img) = images.as_deref_mut()
                && let Some(r) = p.rows.iter().find(|r| !r.art.is_empty())
                && s.art(img, &r.art, x + 7, top + 6, 36, 54)
            {
                39
            } else {
                0
            };
            let width = 150 - art;
            let left = x + 10 + art;
            let h = s.text(400, 0, width, 16, LIGHT, true, title);
            if h > 21 && h <= 49 {
                s.text(
                    left,
                    top + (66 - h) / 2,
                    width,
                    16,
                    if active { MINT } else { LIGHT },
                    true,
                    title,
                );
            } else {
                s.line(
                    left,
                    top + 9,
                    width,
                    16,
                    if active { MINT } else { LIGHT },
                    title,
                );
                s.line(left, top + 34, width, 14, accent, &subtitle);
            }
        }
        self.footer = y + list.len().div_ceil(2) as i32 * 66;
        let count = self.choices.len().div_ceil(self.capacity).max(1);
        s.wash(self.footer, 40, BAR, TEAL);
        s.center(4, self.footer + 8, 116, 16, MINT, "‹   Previous");
        s.center(
            118,
            self.footer + 8,
            116,
            16,
            LIGHT,
            &format!("{} / {count}", self.offset / self.capacity + 1),
        );
        s.center(232, self.footer + 8, 116, 16, MINT, "Next   ›");
        self.footer + 40
    }
}
impl Surface {
    pub(super) unsafe fn line(&self, x: i32, y: i32, w: i32, size: i32, c: u32, t: &str) {
        self.draw_text(x, y, w, size, c, true, t, DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    pub(super) unsafe fn insight(&self, y: i32, name: &str, detail: &str, color: u32) -> i32 {
        let label = match name {
            "AHEAD" => "Next turns",
            "DUOS" => "Duos",
            "ORDER" => "Position",
            "ALLY" => "Partner",
            "RISK" => "Risk",
            "CLEAVE" => "Cleave",
            "SCOUT" => "Scouting",
            "TEAM" => "Team",
            "POWER" => "Power",
            "PLAN" => "Plan",
            "GROWTH" => "Growth",
            _ => name,
        };
        let h = self.text(400, 0, 247, 16, LIGHT, false, detail).max(24) + 16;
        self.round(10, y, 358, h, 10, TILE);
        self.fill(12, y + 9, 3, h - 18, color);
        self.line(21, y + 8, 87, 15, color, label);
        self.text(111, y + 8, 247, 16, LIGHT, false, detail);
        y + h + 6
    }
    pub(super) unsafe fn guide(
        &self,
        page: &Page,
        images: &mut Images,
        show_art: bool,
        combat: bool,
        available: i32,
    ) -> (i32, Vec<(RECT, String)>) {
        let mut hits = vec![];
        let Some(lead) = page.rows.first() else {
            return (0, hits);
        };
        self.wash(0, 68, 0x482931, TEAL);
        self.line(
            14,
            7,
            206,
            14,
            MINT,
            if combat {
                "BUILD   /   LAST SHOP"
            } else {
                if matches!(lead.progress, Some((0, _))) {
                    "POSSIBLE BUILD"
                } else {
                    "LIVE BUILD"
                }
            },
        );
        if let Some((n, total)) = lead.progress {
            self.pill(250, 8, 114, GOLD, &format!("{n} / {total} core"));
            let w = 346 / total.max(1) as i32;
            for i in 0..total {
                self.fill(
                    16 + i as i32 * w,
                    62,
                    w - 4,
                    4,
                    if i < n { MINT } else { EDGE },
                );
            }
        }
        self.line(14, 27, 348, 22, LIGHT, &lead.name);
        let mut y = 74;
        let (reason, tactic) = lead.detail.split_once('\n').unwrap_or(("", &lead.detail));
        if !reason.is_empty() {
            let height = self.text(400, 0, 346, 16, HUD_LILAC, true, reason);
            if y + height + 6 <= available {
                y += self.text(16, y, 346, 16, HUD_LILAC, true, reason) + 6;
            } else if matches!(lead.progress, Some((0, _))) {
                self.fill(9, 4, 224, 21, TEAL);
                self.line(14, 6, 213, 15, GOLD, "STAY FLEXIBLE");
            }
        }
        let h = self.text(400, 0, 346, 16, DIM, false, tactic);
        let targets: Vec<_> = page
            .rows
            .iter()
            .filter(|r| r.target.is_some())
            .take(3)
            .collect();
        if y + h + if targets.is_empty() { 10 } else { 124 } <= available {
            y += self.text(16, y, 346, 16, DIM, false, tactic) + 8;
        }
        let art = show_art
            && y + 200 <= available
            && targets.iter().all(|row| {
                let live = row.target.as_ref().unwrap().3;
                images
                    .read_on(&row.art, 54, 80, if live { TEAL } else { TILE })
                    .is_some()
            });
        let tile_h = if art { 188 } else { 106 };
        for (i, row) in targets.iter().enumerate() {
            let (t, key, loc, live) = row.target.as_ref().unwrap();
            let x = 8 + 122 * i as i32;
            if y + tile_h + 6 > available {
                break;
            }
            self.round(x, y, 116, tile_h, 11, if *live { TEAL } else { TILE });
            let mut top = y + 5;
            self.center(
                x,
                top,
                116,
                14,
                if *key { GOLD } else { HUD_SKY },
                &format!("T{t}  ·  {}", if *key { "Core" } else { "Support" }),
            );
            top += 21;
            if art {
                self.art(images, &row.art, x + 31, top, 54, 80);
                top += 82;
            }
            let name_h = self.text(400, 0, 106, 15, LIGHT, true, &row.name);
            if name_h <= 40 {
                self.draw_text(
                    x + 5,
                    top + (40 - name_h) / 2,
                    106,
                    15,
                    LIGHT,
                    true,
                    &row.name,
                    DT_CENTER | DT_WORDBREAK,
                );
            } else {
                self.center(x + 3, top + 10, 110, 14, LIGHT, &row.name);
            }
            let loc = loc
                .replace("In your tier range", "Available")
                .replace("Upgrade 1 more tier", "Tier up +1")
                .replace(" more tiers", "")
                .replace("Upgrade ", "Tier up +");
            self.center(
                x + 3,
                top + 49,
                110,
                14,
                if *live { MINT } else { DIM },
                &loc,
            );
            hits.push((
                RECT {
                    left: x,
                    top: y,
                    right: x + 116,
                    bottom: y + tile_h,
                },
                row.art.clone(),
            ));
        }
        if !hits.is_empty() {
            y += tile_h + 6;
        }
        if let Some(rate) = page.rows.last().filter(|r| r.name.starts_with('~'))
            && y + 35 <= available
        {
            self.line(16, y + 3, 346, 16, MINT, &rate.name);
            y += 28;
        }
        (y, hits)
    }
}
