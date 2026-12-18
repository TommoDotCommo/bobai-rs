//! Hover a standing without taking mouse input away from the game.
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
        let accent = if old { GOLD } else { MINT };
        let time = match age {
            0 => "This turn".into(),
            1 => "1 turn ago".into(),
            n => format!("{n} turns ago"),
        };
        let title = canvas.text(w + 4, 0, w - 194, 21, LIGHT, true, &board.hero);
        let head = title + 32;
        canvas.wash(0, head, 0x49322b, TEAL);
        canvas.text(14, 3, w - 194, 21, LIGHT, true, &board.hero);
        canvas.pill(
            w - 174,
            9,
            160,
            accent,
            &format!("T{}  ·  {time}", board.turn),
        );
        canvas.line(
            14,
            title + 4,
            w - 28,
            15,
            DIM,
            &format!(
                "Last seen   ·   Tier {}   ·   {}",
                board.tier,
                tribe.split(" · ").next().unwrap_or("Mixed")
            ),
        );
        let top = head + 4;
        let width = (cell - 14).min(74);
        let cards = &board.board[..count as usize];
        let stats = cards.iter().map(scout_keywords).collect::<Vec<_>>();
        let measure =
            |txt: &str, size, bold| canvas.text(w + 4, 0, cell - 14, size, LIGHT, bold, txt);
        let name_h = cards
            .iter()
            .map(|c| measure(&c.name, 16, true))
            .max()
            .unwrap_or(0);
        let tags_h = stats
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| measure(s, 14, false))
            .max()
            .unwrap_or(0);
        let art_h = (width * 3 / 2).min(max_h - top - name_h - tags_h - 112);
        let mut art = false;
        if self.settings.images && art_h >= 70 {
            for c in cards {
                art |= self
                    .images
                    .read_on(&c.card_id, width, art_h, TILE)
                    .is_some();
            }
        }
        let art_h = if art { art_h } else { 0 };
        let tile_h = art_h + name_h + tags_h + 60;
        for (i, c) in cards.iter().enumerate() {
            let x = 10 + cell * i as i32;
            let center = |y, size, col, t: &str| canvas.center(x + 4, y, cell - 12, size, col, t);
            canvas.round(x, top, cell - 5, tile_h, 10, TILE);
            let color = if c.golden { GOLD } else { LIGHT };
            center(top + 1, 13, HUD_LILAC, &format!("#{}", i + 1));
            if art_h > 0
                && !canvas.art(
                    &mut self.images,
                    &c.card_id,
                    x + (cell - 5 - width) / 2,
                    top + 17,
                    width,
                    art_h,
                )
            {
                center(top + art_h / 2, 16, DIM, "No art");
            }
            let y = top + art_h + 18;
            canvas.draw_text(
                x + 5,
                y,
                cell - 14,
                16,
                color,
                true,
                &c.name,
                DT_CENTER | DT_WORDBREAK,
            );
            let y = y + name_h + 1;
            canvas.pill(
                x + 5,
                y,
                cell - 15,
                HUD_SKY,
                &format!("{} / {}", c.attack, c.health),
            );
            canvas.draw_text(
                x + 5,
                y + 26,
                cell - 14,
                14,
                GOLD,
                false,
                &stats[i],
                DT_CENTER | DT_WORDBREAK,
            );
        }
        let y = top + tile_h + 5;
        canvas.line(
            14,
            y,
            w - 28,
            14,
            accent,
            if board.unopposed {
                "Reserve board   ·   Recorded attack / health"
            } else if old {
                "Older snapshot   ·   Attack / health at first attack"
            } else {
                "Left to right   ·   Attack / health at first attack"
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
