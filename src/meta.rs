//! The placement scales differ between Duos teams and Solo players.
use super::*;
const SECTIONS: [(&str, &str); 3] = [
    ("Duos heroes", "Duos"),
    ("Solo heroes", "Solo"),
    ("Solo tribes", "Tribes"),
];
/// Sections present in this list. Solo pages may be hidden for Duos players.
fn sections(pages: &[Page]) -> Vec<(&'static str, &'static str)> {
    SECTIONS
        .into_iter()
        .filter(|(title, _)| pages.iter().any(|p| p.title == *title))
        .collect()
}
pub(super) fn hide_solo(pages: &mut Vec<Page>) {
    pages.retain(|p| p.title == SECTIONS[0].0);
}
pub(super) fn select(pages: &[Page], index: usize, x: i32) -> usize {
    let Some(page) = pages.get(index) else {
        return 0;
    };
    if (32..320).contains(&x) {
        let list = sections(pages);
        let i = (x - 32) as usize * list.len() / 288;
        let section = list.get(i).map_or("", |s| s.0);
        return pages
            .iter()
            .position(|p| p.title == section)
            .unwrap_or(index);
    }
    let start = pages
        .iter()
        .position(|p| p.title == page.title)
        .unwrap_or(index);
    let end = pages
        .iter()
        .rposition(|p| p.title == page.title)
        .unwrap_or(index);
    if x < 32 {
        if index == start { end } else { index - 1 }
    } else if index == end {
        start
    } else {
        index + 1
    }
}
impl Surface {
    pub(super) unsafe fn meta_header(&self, pages: &[Page], page: &Page) {
        self.center(0, NAV, 32, 26, HUD_LILAC, "‹");
        self.center(320, NAV, 32, 26, HUD_LILAC, "›");
        let list = sections(pages);
        let w = 288 / list.len().max(1) as i32;
        for (i, (title, short)) in list.iter().enumerate() {
            let x = 34 + i as i32 * w;
            let active = *title == page.title;
            self.round(x, NAV + 4, w - 4, 30, 9, if active { MINT } else { TILE });
            self.center(
                x,
                NAV + 8,
                w - 4,
                16,
                if active { BG } else { LIGHT },
                short,
            );
        }
    }
    pub(super) unsafe fn rankings(
        &self,
        pages: &[Page],
        page: &Page,
        mut images: Option<&mut Images>,
        short: bool,
    ) -> (i32, Vec<(RECT, String)>) {
        let mut hits = vec![];
        let duos = page.title == SECTIONS[0].0;
        let tribes = page.title == SECTIONS[2].0;
        let total = pages
            .iter()
            .filter(|p| p.title == page.title)
            .map(|p| p.rows.len())
            .sum::<usize>();
        self.wash(0, 36, 0x48312c, TEAL);
        self.line(14, 4, 212, 20, LIGHT, &page.title);
        let Some(TrackerRow::Ranking { rank, .. }) = page.rows.first().map(|r| &r.display) else {
            let h = self.text(
                14,
                64,
                324,
                17,
                LIGHT,
                false,
                "No recent results with enough games. Try Refresh data in the Control Centre.",
            );
            return (h + 76, hits);
        };
        self.center(
            205,
            7,
            139,
            15,
            MINT,
            &if total == 1 {
                "1 eligible".into()
            } else {
                format!("{}–{} of {total}", rank, rank + page.rows.len() - 1)
            },
        );
        let explanation = if duos {
            "Team finish out of 4. Lower is better."
        } else {
            "Finish out of 8. Lower is better."
        };
        let mut y = 40 + self.text(14, 40, 324, 16, LIGHT, true, explanation) + 2;
        y += self.text(
            14,
            y,
            324,
            15,
            DIM,
            false,
            if tribes {
                "BattleBytes · 30+ Solo games per tribe"
            } else {
                "Firestone · 50+ games per hero"
            },
        ) + 5;
        for (x, w, t) in [
            (6, 38, if total > 1 { "#" } else { "" }),
            (45, 158, if tribes { "TRIBE" } else { "HERO" }),
            (207, 65, "AVG."),
            (274, 72, "GAMES"),
        ] {
            self.center(x, y, w, 14, HUD_LILAC, t);
        }
        y += 23;
        for row in &page.rows {
            let TrackerRow::Ranking { rank, avg, games } = row.display else {
                continue;
            };
            let color = match rank {
                1 => GOLD,
                2 | 3 => MINT,
                _ => DIM,
            };
            let art = if let Some(img) = images.as_deref_mut()
                && !row.art.is_empty()
            {
                img.read_on(&row.art, 29, 42, TILE).is_some()
            } else {
                false
            };
            let left = if art { 76 } else { 46 };
            let h = (self.text(400, 0, 206 - left, 16, LIGHT, true, &row.name) + 7).max(if art {
                46
            } else if short {
                34
            } else {
                37
            });
            self.round(7, y, 338, h, 9, TILE);
            if art && let Some(img) = images.as_deref_mut() {
                self.art(img, &row.art, 43, y + (h - 42) / 2, 29, 42);
            }
            let mid = y + h / 2;
            if total > 1 {
                self.center(8, mid - 11, 35, 16, color, &rank.to_string());
            }
            let text_h = self.text(400, 0, 206 - left, 16, LIGHT, true, &row.name);
            self.text(
                left,
                mid - text_h / 2,
                206 - left,
                16,
                LIGHT,
                true,
                &row.name,
            );
            self.pill(
                210,
                mid - 13,
                60,
                if avg < if duos { 2.5 } else { 4.5 } {
                    MINT
                } else {
                    HUD_LILAC
                },
                &format!("{avg:.2}"),
            );
            let count = if games >= 1000 {
                format!("{},{:03}", games / 1000, games % 1000)
            } else {
                games.to_string()
            };
            self.center(271, mid - 11, 72, 15, DIM, &count);
            if !row.art.is_empty() {
                hits.push((
                    RECT {
                        left: 7,
                        top: y,
                        right: 345,
                        bottom: y + h,
                    },
                    row.art.clone(),
                ));
            }
            y += h + 3;
        }
        if tribes {
            y += self.text(
                14,
                y + 6,
                324,
                16,
                GOLD,
                true,
                if total == 1 {
                    "Only one tribe qualifies. There isn’t enough data to compare tribes."
                } else {
                    "These are final boards. Pivot only if your shop and board support the build."
                },
            ) + 14;
        } else if total > page.rows.len() {
            self.center(
                8,
                y + 4,
                336,
                15,
                HUD_LILAC,
                "‹    Use the header arrows for more heroes    ›",
            );
            y += 27;
        }
        (y, hits)
    }
}
