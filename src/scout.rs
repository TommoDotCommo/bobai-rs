//! Hover a standing without taking mouse input away from the game.
use super::pieces::*;
use super::*;
impl Ui {
    pub(super) unsafe fn show_scout(
        &mut self,
        bounds: &RECT,
        anchor: &RECT,
        board: &Seen,
        age: i32,
        tribe: &str,
        index: usize,
    ) {
        let count = board.board.len().min(7) as i32;
        if count == 0 {
            return;
        }
        let right = bounds.right - anchor.right - 10;
        let left = anchor.left - bounds.left - 10;
        let space = left.max(right).max(420).min(bounds.right - bounds.left);
        let cell = ((space - 16) / count).clamp(82, 115);
        let w = (16 + count * cell).max(420).min(bounds.right - bounds.left);
        let cell = (w - 16) / count;
        let max_h = (bounds.bottom - bounds.top).max(1);
        let canvas = Surface::new(w, max_h);
        let old = age > 2;
        let accent = if old { GOLD } else { HUD_SILVER };
        let time = match age {
            0 => "This turn".into(),
            1 => "1 turn ago".into(),
            n => format!("{n} turns ago"),
        };
        let head = 60;
        canvas.lamp(head);
        let half = w - 210;
        let size = if canvas.title_width(&board.hero, 24) > half {
            18
        } else {
            24
        };
        canvas.title(16, 22, half, size, IVORY, &board.hero, DT_LEFT);
        let seen = format!("Turn {}, {}", board.turn, time.to_lowercase());
        let style = DT_RIGHT | DT_SINGLELINE;
        canvas.draw_text(w - 176, 12, 160, 15, accent, true, &seen, style);
        canvas.piece(Piece::Tier, 27., 45., 9.5, &board.tier.to_string());
        let kind = calm(tribe.split(" · ").next().unwrap_or("Mixed"));
        canvas.line(44, 35, w - 60, 15, DIM, &kind);
        let top = head + 6;
        let r = ((cell - 16) as f32 / 2.).min(36.);
        let cards = &board.board[..count as usize];
        let stats = cards.iter().map(scout_keywords).collect::<Vec<_>>();
        let measure = |txt: &str, size, bold| {
            canvas.draw_text(
                w + 4,
                0,
                cell - 8,
                size,
                LIGHT,
                bold,
                txt,
                DT_CENTER | DT_WORDBREAK,
            )
        };
        let name_h = cards
            .iter()
            .map(|c| measure(&c.name, 14, true))
            .max()
            .unwrap_or(0);
        let tags_h = stats
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| measure(s, 13, false))
            .max()
            .unwrap_or(0);
        let art = self.settings.images;
        let art_h = if art { (r * 2.44) as i32 + 6 } else { 8 };
        let tile_h = art_h + name_h + tags_h + 24;
        for (i, c) in cards.iter().enumerate() {
            let x = 8 + cell * i as i32;
            let middle = x as f32 + cell as f32 / 2.;
            if art {
                let at = (middle, top as f32 + r * 1.22 + 1.);
                canvas.medal(
                    &mut self.images,
                    &c.card_id,
                    at,
                    r,
                    Metal::of(c.golden),
                    None,
                );
            }
            let y = top + art_h;
            let side = (cell as f32 / 4.).min(23.);
            canvas.piece(
                Piece::Attack,
                middle - side,
                y as f32 + 1.,
                13.,
                &brief(c.attack),
            );
            canvas.piece(
                Piece::Health,
                middle + side,
                y as f32 + 1.,
                13.,
                &brief(c.health),
            );
            let y = y + 18;
            let color = if c.golden { GOLD } else { LIGHT };
            let style = DT_CENTER | DT_WORDBREAK;
            canvas.draw_text(x + 4, y, cell - 8, 14, color, true, &c.name, style);
            let y = y + name_h + 1;
            canvas.draw_text(x + 4, y, cell - 8, 13, DIM, false, &stats[i], style);
        }
        let y = top + tile_h + 5;
        canvas.line(
            14,
            y,
            w - 28,
            14,
            DIM,
            if board.unopposed {
                "Reserve board, with the stats it was seen with"
            } else if old {
                "An old look, with the stats before the first attack"
            } else {
                "Stats before the first attack"
            },
        );
        let h = (y + 26).min(max_h);
        let x = if right >= w || right >= left {
            anchor.right + 2
        } else {
            anchor.left - w - 42
        };
        let x = x.clamp(bounds.left, bounds.right - w);
        let y = ((anchor.top + anchor.bottom - h) / 2).clamp(bounds.top, bounds.bottom - h);
        self.scout_panel.show(&canvas, x, y, h);
        self.scout_area = Some((
            RECT {
                left: x.min(anchor.right),
                top: y,
                right: (x + w).max(anchor.left),
                bottom: y + h,
            },
            index,
        ));
        self.scout_cards = cards
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let left = x + 8 + cell * i as i32;
                (
                    RECT {
                        left,
                        top: y + top,
                        right: left + cell,
                        bottom: y + top + tile_h,
                    },
                    c.card_id.clone(),
                )
            })
            .collect();
    }
}
