//! Narrow results dashboard. Match lists arrive newest first.
use super::*;

fn result_color(place: i32, mode: &str) -> u32 {
    if place == 1 {
        GOLD
    } else if place <= if mode == "duos" { 2 } else { 4 } {
        MINT
    } else {
        DIM
    }
}
fn short_date(date: &str) -> String {
    let Some((day, time)) = date.split_once(' ') else {
        return date.to_owned();
    };
    let month = day
        .get(5..7)
        .and_then(|s| s.parse::<usize>().ok())
        .and_then(|m| {
            [
                "", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                "Dec",
            ]
            .get(m)
        });
    match (month, day.get(8..10), time.get(..5)) {
        (Some(m), Some(d), Some(t)) => format!("{d} {m}   {t}"),
        _ => date.trim().to_owned(),
    }
}
impl Surface {
    pub(super) unsafe fn run_row(&self, y: i32, item: &TrackerRow) -> Option<i32> {
        match item {
            TrackerRow::Results { mode, placements } => {
                let games = placements.len();
                if games == 0 {
                    return Some(y);
                }
                let cut = if mode == "duos" { 2 } else { 4 };
                let avg = placements.iter().sum::<i32>() as f64 / games as f64;
                let wins = placements.iter().filter(|&&p| p == 1).count();
                let top = placements.iter().filter(|&&p| p <= cut).count();
                self.wash(y, 35, 0x49322b, TEAL);
                self.line(14, y + 6, 154, 17, MINT, &mode.to_uppercase());
                self.center(
                    221,
                    y + 6,
                    120,
                    15,
                    LIGHT,
                    &format!("{games} {}", if games == 1 { "game" } else { "games" }),
                );
                for (i, (label, val, c)) in [
                    ("AVG. PLACE".to_string(), format!("{avg:.2}"), HUD_LILAC),
                    (
                        format!("TOP {cut}"),
                        format!("{:.0}%", 100. * top as f64 / games as f64),
                        MINT,
                    ),
                    ("WINS".to_string(), wins.to_string(), GOLD),
                ]
                .iter()
                .enumerate()
                {
                    let x = 8 + i as i32 * 114;
                    self.round(x, y + 43, 108, 68, 11, tint(*c));
                    self.center(x, y + 49, 108, 14, *c, label);
                    self.center(x, y + 67, 108, 28, LIGHT, val);
                }
                let n = games.min(10);
                self.line(13, y + 120, 220, 14, DIM, "RECENT PLACEMENTS");
                self.line(270, y + 120, 78, 14, MINT, "Latest ›");
                let w = (336 / n as i32).min(50);
                for (i, &p) in placements.iter().take(n).rev().enumerate() {
                    let x = 344 - w * (n - i) as i32;
                    let c = result_color(p, mode);
                    self.round(
                        x,
                        y + 144,
                        w - 3,
                        31,
                        7,
                        if i + 1 == n { c } else { tint(c) },
                    );
                    self.center(
                        x,
                        y + 148,
                        w - 3,
                        17,
                        if i + 1 == n { BG } else { c },
                        &p.to_string(),
                    );
                }
                Some(y + 178)
            }
            TrackerRow::BuildRecord {
                name,
                played,
                wins,
                average,
                first,
            } => {
                let mut top = y;
                if *first {
                    self.line(14, top, 159, 14, HUD_LILAC, "INFERRED BUILDS");
                    for (x, t) in [(171, "Plays"), (230, "Wins"), (286, "Avg.")] {
                        self.center(x, top, 54, 14, DIM, t);
                    }
                    top += 24;
                }
                let h = self.text(400, 0, 157, 16, LIGHT, true, name).max(21) + 10;
                self.fill(14, top, 324, 1, EDGE);
                self.text(14, top + 5, 157, 16, LIGHT, true, name);
                for (x, t, c) in [
                    (171, played.to_string(), DIM),
                    (230, wins.to_string(), GOLD),
                    (286, format!("{average:.2}"), MINT),
                ] {
                    self.center(x, top + (h - 21) / 2, 54, 16, c, &t);
                }
                Some(top + h - 6)
            }
            TrackerRow::Section(label) => {
                self.line(14, y + 4, 318, 14, MINT, label);
                Some(y + 21)
            }
            TrackerRow::Match {
                place,
                hero,
                mode,
                turn,
                date,
                build,
            } => {
                let c = result_color(*place, mode);
                let title = self.text(400, 0, 207, 17, LIGHT, true, hero).max(21);
                let h = title + 43;
                self.row_tile(y, h, false);
                self.round(15, y + 6, 44, 30, 8, tint(c));
                self.center(10, y + 38, 54, 13, DIM, &mode.to_uppercase());
                self.center(15, y + 8, 44, 20, c, &format!("#{place}"));
                self.text(69, y + 6, 207, 17, LIGHT, true, hero);
                self.pill(281, y + 7, 53, HUD_LILAC, &format!("T{turn}"));
                if date.is_empty() {
                    self.line(69, y + title + 10, 245, 14, DIM, "This session");
                } else {
                    self.line(
                        69,
                        y + title + 10,
                        146,
                        15,
                        HUD_SKY,
                        if build.is_empty() { "No build" } else { build },
                    );
                    self.line(222, y + title + 11, 115, 14, DIM, &short_date(date));
                }
                Some(y + h)
            }
            _ => None,
        }
    }
    pub(super) unsafe fn run_choice(&self, y: i32, p: &Page, active: bool) {
        let c = if active { MINT } else { LIGHT };
        self.round(8, y + 3, 336, 50, 10, if active { TEAL } else { TILE });
        self.line(20, y + 6, 239, 17, c, &p.title);
        let detail = match p.rows.first().map(|r| &r.display) {
            Some(TrackerRow::Match { date, .. }) => {
                for (i, r) in p.rows.iter().take(5).enumerate() {
                    if let TrackerRow::Match { mode, place, .. } = &r.display {
                        let x = 298 - i as i32 * 27;
                        let color = result_color(*place, mode);
                        self.round(x, y + 14, 24, 26, 6, tint(color));
                        self.center(x, y + 16, 24, 15, color, &place.to_string());
                    }
                }
                short_date(date)
            }
            Some(TrackerRow::Results { .. }) if p.title == "This session" => {
                "Session results".into()
            }
            Some(TrackerRow::Results { .. }) => "Placement trends and results".into(),
            _ if p.title == "This session" => "No completed games yet".into(),
            _ if p.rows.len() == 1 => "1 review note".into(),
            _ => format!("{} review notes", p.rows.len()),
        };
        self.line(20, y + 28, 275, 14, DIM, &detail);
        self.center(322, y + 11, 18, 19, c, if active { "✓" } else { "›" });
    }
}
