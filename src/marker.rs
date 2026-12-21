//! Compact card markers. The allocated surface is one slot wide at most.
use super::*;

impl Surface {
    unsafe fn marker_width(&self, text: &str, size: i32) -> i32 {
        self.draw_text(
            0,
            0,
            500,
            size,
            LIGHT,
            true,
            text,
            DT_SINGLELINE | DT_CALCRECT,
        )
    }

    pub(super) unsafe fn card_marker(
        &mut self,
        label: &str,
        color: u32,
        slot: Option<i32>,
        grade: Option<char>,
        role: Option<BuildRole>,
        lines: &[(String, u32)],
    ) -> i32 {
        let limit = self.width;
        let (symbol, name, tone) = match role {
            Some(BuildRole::Key) => ("★", "★ Key", GOLD),
            Some(BuildRole::Support) => ("◆", "◆ Support", HUD_SKY),
            None => ("", "", color),
        };
        let action = match label {
            "BUY" => "Buy",
            "PLAY" => "Play",
            "SELL" => "Sell",
            "PASS" => "Pass",
            "PICK" => "Pick",
            "TARGET" => "Target",
            "FREEZE" => "Freeze",
            "BUY → PASS" => "Buy → Pass",
            "TRIPLE" => "Triple",
            "PAIR" => "Pair",
            "BUY · PAIR" => "Buy · Pair",
            "BUY · TRIPLE" => "Buy · Triple",
            _ => label,
        };
        let slot_w = if slot.is_some() { 22 } else { 0 };
        let grade_w = if grade.is_some() { 22 } else { 0 };
        let fixed = slot_w + grade_w;
        let mut font = if slot.is_none() { 16 } else { 14 };
        let mut action_w = if action.is_empty() {
            0
        } else {
            self.marker_width(action, font) + 18
        };
        if fixed + action_w + 6 > limit && action_w > 0 {
            font = 13;
            action_w = self.marker_width(action, font) + 12;
        }
        let mut role_text = name;
        let mut role_w = if role.is_some() {
            self.marker_width(name, 14) + 14
        } else {
            0
        };
        // Move the slot and grade below a long action before shortening the action itself.
        let split = fixed > 0 && action_w + fixed + 6 > limit;
        let solo = action_w + fixed == 0;
        if role_w > 0 && (if split { fixed } else { fixed + action_w }) + role_w + 6 > limit {
            role_text = symbol;
            role_w = 24;
        }
        let wrap_role = !split && role_w > 0 && fixed + action_w + role_w + 6 > limit && !solo;
        let inline = if wrap_role { 0 } else { role_w };
        let mut width = (if split {
            action_w.max(fixed + inline)
        } else {
            fixed + action_w + inline
        } + 6)
            .max(44);
        if wrap_role {
            width = width.max(self.marker_width(name, 14) + 18);
        }
        for (line, _) in lines {
            width = width.max(self.marker_width(line, 13) + 20);
        }
        self.width = width.min(limit);
        let w = self.width;
        let action_w = action_w.min(if split {
            w - 6
        } else {
            (w - 6 - fixed - inline).max(0)
        });
        let mut x = (w - fixed - if split { 0 } else { action_w } - inline) / 2;
        let meta_y = if split { 26 } else { 5 };
        let line_heights: Vec<_> = lines
            .iter()
            .map(
                |(line, _)| match self.text(400, 0, w - 10, 13, LIGHT, true, line) {
                    19..=34 => 34,
                    _ => 18,
                },
            )
            .collect();
        let h = 30
            + if wrap_role || split { 20 } else { 0 }
            + if lines.is_empty() {
                0
            } else {
                line_heights.iter().sum::<i32>() + 7
            };
        let edge = if role.is_some() { tone } else { color };
        self.fill(0, 0, w, h, BG);
        self.round(1, 1, w - 2, h - 2, 13, edge);
        self.round(2, 2, w - 4, h - 4, 12, BG);
        if let Some(n) = slot {
            self.center(x, meta_y, slot_w, 14, DIM, &n.to_string());
            x += slot_w;
        }
        if action_w > 0 {
            let left = if split { (w - action_w) / 2 } else { x };
            self.round(left, 4, action_w, 22, 11, color);
            self.center(
                left,
                if font == 16 { 4 } else { 5 },
                action_w,
                font,
                BG,
                action,
            );
            if !split {
                x += action_w;
            }
        }
        if let Some(g) = grade {
            let tint = match g {
                'S' => GOLD,
                'A' => MINT,
                'B' => HUD_SKY,
                'C' => DIM,
                _ => RED,
            };
            self.center(x, meta_y, grade_w, 15, tint, &g.to_string());
            x += grade_w;
        }
        if wrap_role {
            self.center(
                3,
                26,
                w - 6,
                14,
                tone,
                if self.marker_width(name, 14) > w - 8 {
                    symbol
                } else {
                    name
                },
            );
        } else if role.is_some() {
            self.center(x, meta_y, inline, 14, tone, role_text);
        }
        let mut y = if wrap_role || split { 50 } else { 30 };
        if !lines.is_empty() {
            self.fill(9, y, w - 18, 1, EDGE);
            for ((line, shade), height) in lines.iter().zip(line_heights) {
                if height > 18 {
                    self.draw_text(
                        5,
                        y + 2,
                        w - 10,
                        13,
                        *shade,
                        true,
                        line,
                        DT_CENTER | DT_WORDBREAK,
                    );
                } else {
                    self.center(5, y + 2, w - 10, 13, *shade, line);
                }
                y += height;
            }
        }
        h
    }
}
