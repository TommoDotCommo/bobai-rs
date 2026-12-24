//! Narrow results dashboard. Match lists arrive newest first.
use super::pieces::*;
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
    /// A finishing place on a coin: gold for the win, green for a good game.
    unsafe fn token(&self, (cx, cy): (f32, f32), r: f32, place: i32, mode: &str) {
        let color = result_color(place, mode);
        let (metal, fill) = match color {
            GOLD => (Metal::Gold, 0x5c3c16),
            MINT => (Metal::Iron, 0x1c4a40),
            _ => (Metal::Iron, 0x222f48),
        };
        self.soft((cx, cy), (r + 2., r + 2.), |ink, c, k| {
            ink.disc(c, r * k, fill, 1.);
            ink.band(c, (r * k, r * k), (r * 0.11).max(1.3) * k, metal.shades());
        });
        let size = (r * 1.25) as i32;
        let x = (cx - r).round() as i32;
        let w = (2. * r).round() as i32;
        let text = place.to_string();
        self.title(x, cy.round() as i32, w, size, color, &text, DT_CENTER);
    }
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
                let name = if mode == "duos" { "Duos" } else { "Solo" };
                self.title(16, y + 15, 154, 21, IVORY, name, DT_LEFT);
                let count = format!("{games} {}", if games == 1 { "game" } else { "games" });
                let style = DT_RIGHT | DT_SINGLELINE;
                self.draw_text(200, y + 6, 136, 14, DIM, true, &count, style);
                for (i, (label, val, c)) in [
                    ("Average".to_string(), format!("{avg:.2}"), LIGHT),
                    (
                        format!("Top {cut}"),
                        format!("{:.0}%", 100. * top as f64 / games as f64),
                        LIGHT,
                    ),
                    ("Wins".to_string(), wins.to_string(), GOLD),
                ]
                .iter()
                .enumerate()
                {
                    let x = 8 + i as i32 * 114;
                    self.stat(x, y + 34, 108, label, val, *c);
                }
                let n = games.min(10);
                self.fill(16, y + 87, 320, 1, EDGE);
                self.line(16, y + 93, 220, 14, DIM, "Recent games, latest last");
                let w = (320 / n as i32).min(40);
                for (i, &p) in placements.iter().take(n).rev().enumerate() {
                    let x = 16 + w * i as i32;
                    let r = (w as f32 / 2. - 2.).min(16.);
                    self.token((x as f32 + r, y as f32 + 131.), r, p, mode);
                }
                Some(y + 152)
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
                    self.line(14, top, 159, 14, DIM, "Builds");
                    for (x, t) in [(171, "Plays"), (230, "Wins"), (286, "Avg.")] {
                        self.center(x, top, 54, 14, DIM, t);
                    }
                    top += 24;
                }
                let h = self.text(400, 0, 157, 16, LIGHT, true, name).max(21) + 10;
                self.fill(14, top, 324, 1, EDGE);
                self.text(14, top + 5, 157, 16, LIGHT, true, name);
                for (x, t, c) in [
                    (171, played.to_string(), LIGHT),
                    (230, wins.to_string(), LIGHT),
                    (286, format!("{average:.2}"), LIGHT),
                ] {
                    self.center(x, top + (h - 21) / 2, 54, 16, c, &t);
                }
                Some(top + h - 6)
            }
            TrackerRow::Section(label) => {
                self.line(14, y + 4, 318, 14, DIM, label);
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
                let title = self.text(400, 0, 207, 17, LIGHT, true, hero).max(21);
                let h = title + 37;
                self.row_tile(y, h, false);
                self.token((36., (y + h / 2) as f32), 18., *place, mode);
                self.text(69, y + 6, 207, 17, LIGHT, true, hero);
                let turns = format!("{turn} turns");
                let style = DT_RIGHT | DT_SINGLELINE;
                self.draw_text(270, y + 8, 66, 14, DIM, true, &turns, style);
                if date.is_empty() {
                    self.line(69, y + title + 6, 245, 14, DIM, "This session");
                } else {
                    self.line(
                        69,
                        y + title + 6,
                        146,
                        15,
                        HUD_SILVER,
                        if build.is_empty() { "No build" } else { build },
                    );
                    let style = DT_RIGHT | DT_SINGLELINE;
                    self.draw_text(
                        216,
                        y + title + 7,
                        120,
                        14,
                        DIM,
                        true,
                        &short_date(date),
                        style,
                    );
                }
                Some(y + h)
            }
            _ => None,
        }
    }
    pub(super) unsafe fn run_choice(&self, y: i32, p: &Page, active: bool) {
        let c = if active { GOLD } else { LIGHT };
        if active {
            self.round(8, y + 2, 336, 52, 9, RAISED);
        } else {
            self.row_tile(y + 2, 52, false);
        }
        self.line(20, y + 6, 239, 17, c, &p.title);
        let detail = match p.rows.first().map(|r| &r.display) {
            Some(TrackerRow::Match { date, .. }) => {
                for (i, r) in p.rows.iter().take(5).enumerate() {
                    if let TrackerRow::Match { mode, place, .. } = &r.display {
                        let x = 308. - i as f32 * 27.;
                        self.token((x, y as f32 + 28.), 12., *place, mode);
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
