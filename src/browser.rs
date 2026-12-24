//! The library expands the existing interactive header. The playfield stays
//! click-through as soon as a page is chosen.
use super::pieces::*;
use super::*;
use mechabob::ink::Glyph;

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
                s.center(0, y + 6, 176, 16, GOLD, "‹ Previous");
                s.center(176, y + 6, 176, 16, GOLD, "Next ›");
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
                if active {
                    s.round(x + 3, y + 3, w - 6, 34, 8, EDGE);
                    s.round(x + 4, y + 4, w - 8, 32, 7, RAISED);
                }
                let at = (x as f32 + w as f32 / 2., y as f32 + 20.);
                s.piece(Piece::Tier, at.0, at.1, 11., &t.to_string());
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
            if active {
                s.round(x, top + 2, 168, 52, 9, RAISED);
            }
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
            let accent = if pinned || available_key { GOLD } else { DIM };
            let art = p.rows.iter().find(|r| !r.art.is_empty());
            let left = if matches!(tab, 2 | 3)
                && let Some(images) = images.as_deref_mut()
                && let Some(row) = art
            {
                let metal = Metal::of(pinned || available_key);
                let at = (x as f32 + 23., top as f32 + 28.);
                s.medal(images, &row.art, at, 17.5, metal, None);
                x + 48
            } else {
                x + 10
            };
            let width = x + 166 - left;
            let tone = if active { GOLD } else { LIGHT };
            let h = s.text(500, 0, width, 15, LIGHT, true, title);
            if !pinned && !available_key && h > 26 && h <= 52 {
                s.text(left, top + (56 - h) / 2, width, 15, tone, true, title);
            } else {
                let size = if h > 26 { 14 } else { 15 };
                s.line(left, top + 8, width, size, tone, title);
                s.line(left, top + 28, width, 13, accent, &subtitle);
            }
        }
        self.footer = y + list.len().div_ceil(2) as i32 * 56;
        let count = self.choices.len().div_ceil(self.capacity).max(1);
        if count == 1 {
            return self.footer;
        }

        s.center(4, self.footer + 8, 116, 16, GOLD, "‹   Previous");
        s.center(
            118,
            self.footer + 8,
            116,
            16,
            LIGHT,
            &format!("{} / {count}", self.offset / self.capacity + 1),
        );
        s.center(232, self.footer + 8, 116, 16, GOLD, "Next   ›");
        self.footer + 40
    }
}
impl Surface {
    pub(super) unsafe fn line(&self, x: i32, y: i32, w: i32, size: i32, c: u32, t: &str) {
        self.draw_text(x, y, w, size, c, true, t, DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    /// How a hint is called, its picture, and whether it fits on one line.
    unsafe fn insight_shape(&self, name: &str, detail: &str) -> (&'static str, Glyph, i32, i32) {
        let (label, glyph) = match name {
            "Hold" => ("Hold", Glyph::Hand),
            "Locked" => ("Locked", Glyph::Shield),
            "AHEAD" => ("Next turns", Glyph::Eye),
            "DUOS" => ("Duos", Glyph::Pair),
            "ORDER" => ("Position", Glyph::Swap),
            "ALLY" => ("Partner", Glyph::Pair),
            "RISK" => ("Risk", Glyph::Skull),
            "CLEAVE" => ("Cleave", Glyph::Shield),
            "SCOUT" => ("Scouting", Glyph::Eye),
            "TEAM" => ("Team", Glyph::Pair),
            "POWER" => ("Power", Glyph::Bolt),
            "PLAN" => ("Plan", Glyph::Star),
            "GROWTH" => ("Growth", Glyph::Up),
            "LESSON" => ("Lesson", Glyph::Note),
            "DIP" => ("Watch out", Glyph::Note),
            "ODDS" => ("Odds", Glyph::Eye),
            "VS" => ("Opponent", Glyph::Eye),
            _ => ("Tip", Glyph::Note),
        };
        let lead = self.width_of(label, 15) + 9;
        let one = self.text(500, 0, 320 - lead, 15, LIGHT, false, detail) <= 22;
        let h = if one {
            26
        } else {
            self.text(500, 0, 320, 15, LIGHT, false, detail) + 25
        };
        (label, glyph, if one { lead } else { 0 }, h)
    }
    pub(super) unsafe fn insight_height(&self, name: &str, detail: &str) -> i32 {
        self.insight_shape(name, detail).3
    }
    /// A hint: what it is about in colour, then the hint itself.
    pub(super) unsafe fn insight(&self, y: i32, name: &str, detail: &str, color: u32) -> i32 {
        let (label, glyph, lead, h) = self.insight_shape(name, detail);
        let detail = &calm(detail);
        let tone = (color & 0xff) << 16 | color & 0xff00 | color >> 16;
        self.glyph(glyph, 16, y + 3, 18, tone);
        self.line(42, y + 1, 320, 15, color, label);
        let top = if lead > 0 { y + 1 } else { y + 20 };
        self.text(42 + lead, top, 322 - lead, 15, LIGHT, false, detail);
        y + h + 3
    }
    /// The build to work toward: portraits in gold carry it, silver ones help.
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
        self.lamp(44);
        let mut side = self.width_of(label, 13);
        let tone = if flexible { DIM } else { SPARK };
        let right = |y, color, t: &str| {
            self.draw_text(222, y, 140, 13, color, true, t, DT_RIGHT | DT_SINGLELINE);
        };
        if let Some((keys, total)) = lead.progress {
            let count = format!("★ {keys} of {total}");
            right(6, tone, label);
            right(22, GOLD, &count);
            side = side.max(self.width_of(&count, 13));
        } else {
            right(12, tone, label);
        }
        let room = 338 - side;
        let size = if self.title_width(&lead.name, 21) > room {
            17
        } else {
            21
        };
        self.title(16, 22, room, size, IVORY, &lead.name, DT_LEFT);
        let mut y = 46;
        let (_, tactic) = lead.detail.split_once('\n').unwrap_or(("", &lead.detail));
        let tactic = &calm(tactic);
        let hint = self.text(500, 0, 346, 15, DIM, false, tactic);
        if y + hint + rows * 50 + 9 <= available {
            y += self.text(16, y, 346, 15, DIM, false, tactic) + 6;
        }
        let role = |key: bool| if key { Metal::Gold } else { Metal::Silver };
        if n > 0 && available - y < rows * 42 {
            // Short windows still retain a hover target for every card.
            let w = 366 / n;
            let h = (available - y - 3).clamp(20, 78);
            for (i, (row, (_, key, _, live))) in targets.iter().enumerate() {
                let x = 6 + i as i32 * w;
                if *live {
                    self.round(x, y, w - 3, h, 6, DEEP);
                }
                let color = if *key { GOLD } else { HUD_SILVER };
                let r = ((w - 9) as f32 / 2.).min((h - 6) as f32 / 2.44);
                let at = (x as f32 + (w - 3) as f32 / 2., y as f32 + h as f32 / 2.);
                if !show_art || h < 34 || images.face(&row.art).is_none() {
                    self.center(x, y + (h - 19) / 2, w - 3, 14, color, &row.name);
                } else {
                    self.medal(images, &row.art, at, r, role(*key), None);
                }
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
        let stride = ((available - y - 3) / rows.max(1)).clamp(40, 52);
        for (i, (row, (tier, key, loc, live))) in targets.iter().enumerate() {
            let x = 8 + (i as i32 % 2) * 183;
            let top = y + i as i32 / 2 * stride;
            let h = stride - 3;
            let board = loc.starts_with("Board");
            let unavailable = loc.starts_with("Out");
            // Within reach right now.
            if *live {
                self.round(x, top, 179, h, 9, DEEP);
            }
            let r = (h as f32 / 2. - 2.) / 1.22;
            let left = if show_art && !row.art.is_empty() {
                let at = (x as f32 + r + 5., top as f32 + h as f32 / 2.);
                self.medal(images, &row.art, at, r, role(*key), None);
                x + 2 * r as i32 + 13
            } else {
                x + 8
            };
            let w = x + 177 - left;
            let color = if unavailable {
                DIM
            } else if *live {
                SPARK
            } else {
                LIGHT
            };
            let mid = top + h / 2;
            let size = (12..=14)
                .rev()
                .find(|&size| self.width_of(&row.name, size) <= w)
                .unwrap_or(12);
            // A very long name takes a second line and moves its place down.
            let long = h >= 48 && self.width_of(&row.name, 12) > w;
            let mid = if long {
                self.text(left, top - 1, w, 12, color, true, &row.name);
                mid + 7
            } else {
                self.line(left, mid - 4 - size, w, size, color, &row.name);
                mid
            };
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
            let mut start = left;
            if *tier > 0 {
                let at = (left as f32 + 8., mid as f32 + 10.);
                self.piece(Piece::Tier, at.0, at.1, 7.5, &tier.to_string());
                start += 21;
            }
            let tone = if loc.ends_with("Triple") {
                GOLD
            } else if *live || board {
                SPARK
            } else {
                DIM
            };
            self.line(start, mid + 1, left + w - start, 13, tone, &loc);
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
            let mid = y - 2 - stride / 2;
            if let Some((headline, budget)) = summary {
                self.center(191, mid - 19, 179, 14, SPARK, headline);
                self.center(191, mid, 179, 13, DIM, budget);
            } else {
                self.center(191, mid - 18, 179, 13, GOLD, "Gold: key card");
                self.center(191, mid, 179, 13, HUD_SILVER, "Silver: support");
            }
        } else if let Some((headline, budget)) = summary
            && y + 24 <= available
        {
            self.line(16, y, 176, 14, SPARK, headline);
            self.line(194, y, 172, 14, DIM, budget);
            y += 24;
        }
        (y, hits)
    }
}
