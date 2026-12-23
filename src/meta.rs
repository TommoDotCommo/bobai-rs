//! The placement scales differ between Duos teams and Solo players.
use super::pieces::*;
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
        self.center(0, NAV - 1, 32, 26, DIM, "‹");
        self.center(320, NAV - 1, 32, 26, DIM, "›");
        let list = sections(pages);
        let w = 288 / list.len().max(1) as i32;
        for (i, (title, short)) in list.iter().enumerate() {
            let x = 34 + i as i32 * w;
            let active = *title == page.title;
            if active {
                self.round(x, NAV + 4, w - 4, 30, 8, EDGE);
                self.round(x + 1, NAV + 5, w - 6, 28, 7, RAISED);
            }
            self.center(
                x,
                NAV + 8,
                w - 4,
                16,
                if active { IVORY } else { DIM },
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
        self.title(16, 18, 212, 22, IVORY, &page.title, DT_LEFT);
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
            DIM,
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
        let mut y = 40 + self.text(16, 40, 320, 16, LIGHT, true, explanation) + 2;
        y += self.text(
            16,
            y,
            320,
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
            (45, 158, if tribes { "Tribe" } else { "Hero" }),
            (207, 65, "Average"),
            (274, 72, "Games"),
        ] {
            self.center(x, y, w, 13, DIM, t);
        }
        y += 23;
        for row in &page.rows {
            let TrackerRow::Ranking { rank, avg, games } = row.display else {
                continue;
            };
            let color = match rank {
                1 => GOLD,
                2 | 3 => LIGHT,
                _ => DIM,
            };
            let art = if let Some(img) = images.as_deref_mut()
                && !row.art.is_empty()
            {
                img.face(&row.art).is_some()
            } else {
                false
            };
            let left = if art { 81 } else { 46 };
            let h = (self.text(400, 0, 206 - left, 16, LIGHT, true, &row.name) + 7).max(if art {
                46
            } else if short {
                34
            } else {
                37
            });
            self.fill(16, y + h + 1, 320, 1, EDGE);
            if art && let Some(img) = images.as_deref_mut() {
                let at = (57., y as f32 + h as f32 / 2.);
                let metal = Metal::of(rank == 1 && total > 1);
                self.medal(img, &row.art, at, 16., metal, None);
            }
            let mid = y + h / 2;
            if total > 1 {
                self.title(6, mid, 34, 19, color, &rank.to_string(), DT_CENTER);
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
            let good = avg < if duos { 2.5 } else { 4.5 };
            let tone = if good { MINT } else { LIGHT };
            self.title(210, mid, 60, 20, tone, &format!("{avg:.2}"), DT_CENTER);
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
            y += h + 4;
        }
        if tribes {
            y += self.text(
                16,
                y + 6,
                320,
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
                DIM,
                "‹    Use the header arrows for more heroes    ›",
            );
            y += 27;
        }
        (y, hits)
    }
}
