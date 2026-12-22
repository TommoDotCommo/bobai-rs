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
                    if active { RAISED } else { TILE },
                );
                s.center(
                    x + 3,
                    y + 8,
                    w - 6,
                    16,
                    if active { GOLD } else { DIM },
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
            let title = &calm(if tab == 2 {
                p.title.split(" · ").nth(1).unwrap_or(&p.title)
            } else {
                &p.title
            });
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
            if !pinned && !available_key && h > 26 && h <= 52 {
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
                    if h > 26 { 14 } else { 16 },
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
        s.fill(0, self.footer, 352, 40, BAR);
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
        // Short tips stay on one line. Longer ones get the full width.
        let lead = self.width_of(label, 14) + 12;
        let one = self.text(400, 0, 328 - lead, 15, LIGHT, false, detail) <= 22;
        let h = if one {
            30
        } else {
            self.text(400, 0, 328, 15, LIGHT, false, detail) + 33
        };
        self.round(10, y, 358, h, 9, TILE);
        self.round(10, y + 8, 3, h - 16, 1, color);
        self.line(23, y + 6, 328, 14, color, label);
        if one {
            self.text(23 + lead, y + 5, 328 - lead, 15, LIGHT, false, detail);
        } else {
            self.text(23, y + 25, 328, 15, LIGHT, false, detail);
        }
        y + h + 4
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
        let mut targets: Vec<_> = page
            .rows
            .iter()
            .filter_map(|r| r.target.as_ref().map(|t| (r, t)))
            .collect();
        // Keep cards in place across refreshes, even as shop locations change.
        targets.sort_by_key(|(row, (tier, key, _, _))| (!key, *tier, &row.name));
        let n = targets.len() as i32;
        let rows = (n + 1) / 2;
        let flexible = !pinned && matches!(lead.progress, Some((0, _)));
        let label = if combat {
            "Last shop"
        } else if pinned {
            "Pinned build"
        } else if flexible {
            "Stay flexible"
        } else {
            "Live build"
        };
        self.fill(0, 0, ADVISOR_WIDTH, 44, BAR);
        self.line(14, 9, 226, 18, LIGHT, &lead.name);
        let right = |y, color, t: &str| {
            self.draw_text(246, y, 118, 13, color, true, t, DT_RIGHT | DT_SINGLELINE);
        };
        right(4, if flexible { DIM } else { MINT }, label);
        if let Some((keys, total)) = lead.progress {
            right(21, GOLD, &format!("★ {keys} of {total}"));
        }
        let mut y = 49;
        let (_, tactic) = lead.detail.split_once('\n').unwrap_or(("", &lead.detail));
        let hint = self.text(400, 0, 352, 15, DIM, false, tactic);
        if y + hint + rows * 62 + 9 <= available {
            y += self.text(13, y, 352, 15, DIM, false, tactic) + 5;
        }
        if n > 0 && available - y < rows * 42 {
            // Short windows still retain a hover target for every card.
            let w = 366 / n;
            let h = (available - y - 3).clamp(20, 78);
            for (i, (row, (_, key, _, live))) in targets.iter().enumerate() {
                let x = 6 + i as i32 * w;
                self.round(x, y, w - 3, h, 6, if *live { TEAL } else { TILE });
                let color = if *key { GOLD } else { HUD_SKY };
                if !show_art || h < 42 || !self.art(images, &row.art, x + 2, y + 1, w - 7, h - 5) {
                    self.center(x, y + (h - 19) / 2, w - 3, 14, color, &row.name);
                }
                self.fill(x + 5, y + h - 3, w - 13, 2, color);
                hits.push((
                    RECT {
                        left: x,
                        top: y,
                        right: x + w - 3,
                        bottom: y + h,
                    },
                    row.art.clone(),
                ));
            }
            return (y + h + 3, hits);
        }
        let stride = ((available - y - 3) / rows.max(1)).clamp(40, 64);
        for (i, (row, (tier, key, loc, live))) in targets.iter().enumerate() {
            let x = 8 + (i as i32 % 2) * 183;
            let top = y + i as i32 / 2 * stride;
            let h = stride - 4;
            let board = loc.starts_with("Board");
            let unavailable = loc.starts_with("Out");
            let tone = if *key { GOLD } else { HUD_SKY };
            self.round(
                x,
                top,
                179,
                h,
                8,
                if *live {
                    TEAL
                } else if board {
                    RAISED
                } else {
                    TILE
                },
            );
            let art = show_art
                && h >= 54
                && !row.art.is_empty()
                && self.art(images, &row.art, x + 4, top + (h - 48) / 2, 34, 48);
            let left = x + if art { 41 } else { 7 };
            let w = x + 175 - left;
            let title_h = self.text(400, 0, w, 14, LIGHT, true, &row.name);
            let color = if unavailable {
                DIM
            } else if *live {
                MINT
            } else {
                LIGHT
            };
            let lines = if title_h <= h - 18 { title_h } else { 18 };
            let ty = top + (h - lines - 18) / 2;
            if lines > 23 {
                self.text(left, ty, w, 14, color, true, &row.name);
            } else {
                self.line(left, ty, w, 14, color, &row.name);
            }
            let loc = if let TrackerRow::BuildCard { compact, .. } = &row.display {
                compact
            } else {
                loc
            };
            let loc = loc
                .replace("In your tier range", "Available")
                .replace("Upgrade 1 more tier", "Tier +1")
                .replace(" more tiers", "")
                .replace("Upgrade ", "Tier +");
            let symbol = if *key { "★" } else { "◆" };
            let tag = if *tier > 0 {
                format!("{symbol} T{tier}")
            } else {
                symbol.into()
            };
            self.line(left, ty + lines, 41, 13, tone, &tag);
            self.line(
                left + 42,
                ty + lines,
                w - 42,
                13,
                if loc.ends_with("Triple") {
                    GOLD
                } else if *live || board {
                    MINT
                } else {
                    DIM
                },
                &loc,
            );
            hits.push((
                RECT {
                    left: x,
                    top,
                    right: x + 179,
                    bottom: top + h,
                },
                row.art.clone(),
            ));
        }
        y += rows * stride + 2;
        let summary = page.build_summary();
        if n % 2 == 1 {
            let top = y - stride - 2;
            let mid = top + (stride - 4) / 2;
            self.round(191, top, 179, stride - 4, 8, BG);
            if let Some((headline, budget)) = summary {
                self.center(191, mid - 19, 179, 14, MINT, headline);
                self.center(191, mid, 179, 13, DIM, budget);
            } else {
                self.center(191, mid - 18, 179, 13, GOLD, "★  Key card");
                self.center(191, mid, 179, 13, HUD_SKY, "◆  Support");
            }
        } else if let Some((headline, budget)) = summary
            && y + 24 <= available
        {
            self.line(12, y, 180, 14, MINT, headline);
            self.line(194, y, 179, 14, DIM, budget);
            y += 24;
        }
        (y, hits)
    }
}
