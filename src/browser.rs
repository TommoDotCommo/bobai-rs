//! The library expands the existing interactive header. The playfield stays
//! click-through as soon as a page is chosen.
use super::*;

#[derive(Default)]
pub(super) struct Browser {
    pub open: bool,
    pub pin: Option<String>,
    pub key_offers: std::collections::HashSet<String>,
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
                ((y - top) / 56 * 2 + x / 176) as usize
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
        self.capacity = ((available - y - 40) / 56).clamp(1, 6) as usize * 2;
        if self.offset >= self.choices.len() {
            self.offset = 0
        }
        let list = &self.choices[self.offset..self.choices.len().min(self.offset + self.capacity)];
        for (i, &idx) in list.iter().enumerate() {
            let p = &pages[idx];
            let x = 5 + (i % 2) as i32 * 176;
            let top = y + (i / 2) as i32 * 56;
            let active = idx == index;
            let pinned = tab == 3 && self.pin.as_ref() == Some(&p.title);
            s.round(x, top + 3, 166, 50, 10, if active { TEAL } else { TILE });
            let title = if tab == 2 {
                p.title.split(" · ").nth(1).unwrap_or(&p.title)
            } else {
                &p.title
            };
            let available_key = tab == 3 && self.key_offers.contains(&p.title);
            let subtitle = if available_key {
                if pinned {
                    "★ Key · Pinned".into()
                } else {
                    "★ Key available".into()
                }
            } else if pinned {
                "Pinned".into()
            } else if tab == 2 {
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
            let accent = if pinned {
                GOLD
            } else if active {
                MINT
            } else if tab == 3 {
                GOLD
            } else {
                HUD_LILAC
            };
            s.fill(x + 2, top + 12, 3, 30, accent);
            let art = if !pinned
                && !available_key
                && matches!(tab, 2 | 3)
                && let Some(img) = images.as_deref_mut()
                && let Some(r) = p.rows.iter().find(|r| !r.art.is_empty())
                && s.art(img, &r.art, x + 7, top + 4, 32, 48)
            {
                34
            } else {
                0
            };
            let width = 150 - art;
            let left = x + 10 + art;
            let h = s.text(400, 0, width, 16, LIGHT, true, title);
            if !pinned && !available_key && h > 21 && h <= 49 {
                s.text(
                    left,
                    top + (56 - h) / 2,
                    width,
                    16,
                    if active { MINT } else { LIGHT },
                    true,
                    title,
                );
            } else {
                s.line(
                    left,
                    top + 6,
                    width,
                    if h > 21 { 14 } else { 16 },
                    if active { MINT } else { LIGHT },
                    title,
                );
                s.line(left, top + 29, width, 14, accent, &subtitle);
            }
        }
        self.footer = y + list.len().div_ceil(2) as i32 * 56;
        let count = self.choices.len().div_ceil(self.capacity).max(1);
        if count == 1 {
            return self.footer;
        }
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
        let h = self.text(400, 0, 247, 16, LIGHT, false, detail).max(20) + 10;
        self.round(10, y, 358, h, 10, TILE);
        self.fill(12, y + 9, 3, h - 18, color);
        self.line(21, y + 5, 87, 15, color, label);
        self.text(111, y + 5, 247, 16, LIGHT, false, detail);
        y + h + 2
    }
    pub(super) unsafe fn guide(
        &self,
        page: &Page,
        images: &mut Images,
        show_art: bool,
        combat: bool,
        pinned: bool,
        available: i32,
    ) -> (i32, Vec<(RECT, String)>) {
        let mut hits = vec![];
        let Some(lead) = page.rows.first() else {
            return (0, hits);
        };
        let label = if pinned {
            "Pinned build"
        } else if combat {
            "Last shop"
        } else if !pinned && matches!(lead.progress, Some((0, _))) {
            "Possible build"
        } else {
            "Live build"
        };
        let name_h = self.text(400, 0, 247, 19, LIGHT, true, &lead.name).max(35);
        let mut y = name_h + 10;
        self.wash(0, y, 0x482931, TEAL);
        let h = self.text(400, 0, 247, 19, LIGHT, true, &lead.name);
        self.text(12, (y - h) / 2, 247, 19, LIGHT, true, &lead.name);
        self.center(259, 3, 112, 14, MINT, label);
        if let Some((n, total)) = lead.progress
            && total > 0
        {
            self.center(259, 20, 112, 15, GOLD, &format!("{n} / {total} key"));
        }
        y += 4;
        let (reason, tactic) = lead.detail.split_once('\n').unwrap_or(("", &lead.detail));
        if !reason.is_empty() {
            let height = self.text(400, 0, 346, 16, HUD_LILAC, true, reason);
            if y + height + 6 <= available {
                y += self.text(16, y, 346, 16, HUD_LILAC, true, reason) + 2;
            } else if !pinned && matches!(lead.progress, Some((0, _))) {
                self.fill(259, 1, 112, 19, TEAL);
                self.center(259, 2, 112, 14, GOLD, "Stay flexible");
            }
        }
        let h = self.text(400, 0, 346, 16, DIM, false, tactic);
        let targets: Vec<_> = page
            .rows
            .iter()
            .filter(|r| r.target.is_some())
            .take(3)
            .collect();
        if y + h + if targets.is_empty() { 10 } else { 100 } <= available {
            y += self.text(16, y, 346, 16, DIM, false, tactic) + 4;
        }
        let available_rows = available - y - 4;
        let tile_h = if available_rows >= 126 { 40 } else { 30 };
        for row in &targets {
            let (tier, key, loc, live) = row.target.as_ref().unwrap();
            if y + tile_h + 2 > available {
                break;
            }
            let loc = loc
                .replace("In your tier range", "Available")
                .replace("Upgrade 1 more tier", "Tier up +1")
                .replace(" more tiers", "")
                .replace("Upgrade ", "Tier up +");
            self.round(8, y, 362, tile_h, 8, if *live { TEAL } else { TILE });
            let art =
                show_art && tile_h >= 40 && self.art(images, &row.art, 12, y + 1, 31, tile_h - 2);
            let x = if art { 48 } else { 14 };
            let color = if *key { GOLD } else { HUD_SKY };
            if tile_h >= 40 {
                self.line(
                    x,
                    y + (tile_h - 40) / 2,
                    315,
                    16,
                    if *live { MINT } else { LIGHT },
                    &row.name,
                );
                self.line(
                    x,
                    y + (tile_h - 40) / 2 + 21,
                    117,
                    14,
                    color,
                    &format!("T{tier}  ·  {}", if *key { "★ Key" } else { "Support" }),
                );
                self.line(
                    x + 120,
                    y + (tile_h - 40) / 2 + 21,
                    196,
                    14,
                    if *live { MINT } else { DIM },
                    &loc,
                );
            } else {
                self.line(x, y + 4, 36, 15, color, &format!("T{tier}"));
                self.line(x + 33, y + 4, 203, 15, LIGHT, &row.name);
                self.center(252, y + 5, 114, 14, if *live { MINT } else { DIM }, &loc);
            }
            hits.push((
                RECT {
                    left: 8,
                    top: y,
                    right: 370,
                    bottom: y + tile_h,
                },
                row.art.clone(),
            ));
            y += tile_h + 2;
        }
        y += 3;
        if let Some(rate) = page.rows.last().filter(|r| r.name.starts_with('~'))
            && y + 35 <= available
        {
            self.line(16, y + 3, 346, 16, MINT, &rate.name);
            y += 28;
        }
        (y, hits)
    }
}
