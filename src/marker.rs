//! Compact card markers. The allocated surface is one slot wide at most.
use super::*;

// Render small type and curves at 3x, then resolve into the top-left of the
// same DIB. GDI draws opaque colours, so reserve pure black for transparent samples.
const SCALE: i32 = 3;
const HEIGHT: i32 = 160;
impl Surface {
    pub(super) unsafe fn marker(limit: i32) -> Self {
        let mut info: BITMAPINFO = std::mem::zeroed();
        let header = &mut info.bmiHeader;
        header.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        header.biWidth = limit * SCALE;
        header.biHeight = -HEIGHT * SCALE;
        header.biPlanes = 1;
        header.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bmp.is_null() && !bits.is_null());
        // Initialise the entire stride, including padding outside the measured label.
        bits.cast::<u32>()
            .write_bytes(0, (limit * HEIGHT * SCALE * SCALE) as usize);
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, TRANSPARENT as i32);
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 1, 1, null_mut());
        SetViewportExtEx(dc, SCALE, SCALE, null_mut());
        Self {
            dc,
            bmp,
            old,
            width: limit,
            marker_bits: Some((bits.cast(), info.bmiHeader.biWidth as usize)),
            art_bounds: Default::default(),
        }
    }

    unsafe fn resolve_marker(&self, h: i32) {
        let (ptr, stride) = self.marker_bits.unwrap();
        assert!((1..=HEIGHT).contains(&h) && self.width * SCALE <= stride as i32);
        GdiFlush();
        SetMapMode(self.dc, MM_TEXT);
        // Each output precedes the next unread source block. UpdateLayeredWindow
        // expects premultiplied BGRA, so zero samples already have the right weight.
        let pixels = std::slice::from_raw_parts_mut(ptr, stride * (h * SCALE) as usize);
        for y in 0..h as usize {
            for x in 0..self.width as usize {
                let mut sums = [0u16; 4];
                for dy in 0..SCALE as usize {
                    let i = (y * SCALE as usize + dy) * stride + x * SCALE as usize;
                    for &p in &pixels[i..i + SCALE as usize] {
                        let [b, g, r, _] = p.to_le_bytes();
                        sums[0] += b as u16;
                        sums[1] += g as u16;
                        sums[2] += r as u16;
                        if p & 0xffffff != 0 {
                            sums[3] += 255;
                        }
                    }
                }
                pixels[y * stride + x] = u32::from_le_bytes(sums.map(|v| ((v + 4) / 9) as u8));
            }
        }
    }

    unsafe fn emblem(&self, x: i32, y: i32, key: bool) {
        let points: &[(i32, i32)] = if key {
            &[
                (0, -8),
                (2, -3),
                (8, -2),
                (4, 2),
                (5, 7),
                (0, 4),
                (-5, 7),
                (-4, 2),
                (-8, -2),
                (-2, -3),
            ]
        } else {
            &[(0, -8), (7, 0), (0, 8), (-7, 0)]
        };
        let palette = if key {
            [0xb5f6ff, 0x5dd7ff, 0x3096f4, 0x61c7ff]
        } else {
            [0xffeecc, 0xffbe77, 0xf48653, 0xffcf96]
        };
        let old_pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
        for (i, &(a, b)) in points.iter().enumerate() {
            let (c, d) = points[(i + 1) % points.len()];
            let face = [
                POINT { x, y },
                POINT { x: x + a, y: y + b },
                POINT { x: x + c, y: y + d },
            ];
            let brush = CreateSolidBrush(palette[i % 4]);
            let old = SelectObject(self.dc, brush);
            Polygon(self.dc, face.as_ptr(), 3);
            SelectObject(self.dc, old);
            DeleteObject(brush);
        }
        SelectObject(self.dc, old_pen);
    }

    unsafe fn role_label(&self, x: i32, y: i32, w: i32, key: bool, tone: u32) {
        let title = if key { "Key" } else { "Support" };
        let tw = self.marker_width(title, 14);
        if w >= tw + 24 {
            let start = x + (w - tw - 21) / 2;
            self.emblem(start + 8, y + 10, key);
            self.center(start + 19, y, tw + 4, 14, tone, title);
        } else {
            self.emblem(x + w / 2, y + 10, key);
        }
    }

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
        let key = role == Some(BuildRole::Key);
        let (name, tone) = if key {
            ("Key", GOLD)
        } else {
            ("Support", HUD_SKY)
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
            self.marker_width(action, font) + 19
        };
        if fixed + action_w + 6 > limit && action_w > 0 {
            font = 13;
            action_w = self.marker_width(action, font) + 12;
        }

        let mut role_w = if role.is_some() {
            self.marker_width(name, 14) + 33
        } else {
            0
        };
        // Move the slot and grade below a long action before shortening the action itself.
        let split = fixed > 0 && action_w + fixed + 6 > limit;
        let solo = action_w + fixed == 0;
        if role_w > 0 && (if split { fixed } else { fixed + action_w }) + role_w + 6 > limit {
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
            width = width.max(self.marker_width(name, 14) + 33);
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

        self.round(0, 0, w - 1, h - 1, 9, 0x120b0a);
        let (edge, shade) = match role {
            Some(BuildRole::Key) => (0x476480, 0x253347),
            Some(BuildRole::Support) => (0x986442, 0x492f1b),
            None if color == MINT => (0x716736, 0x353920),
            _ => (0x584638, 0x362420),
        };
        self.round(1, 1, w - 3, h - 3, 8, edge);
        let region = CreateRoundRectRgn(
            2 * SCALE,
            2 * SCALE,
            (w - 2) * SCALE + 1,
            (h - 2) * SCALE + 1,
            14 * SCALE,
            14 * SCALE,
        );
        SelectClipRgn(self.dc, region);
        DeleteObject(region);
        self.wash(0, h, 0x251711, shade);
        SelectClipRgn(self.dc, null_mut());
        if role.is_some() && action_w > 0 && inline > 0 && !split {
            self.fill(x + slot_w + action_w + grade_w - 1, 8, 1, 14, 0x57473f);
        }
        if let Some(n) = slot {
            self.round(x + 2, meta_y + 1, 17, 17, 5, 0x46352d);
            self.center(x, meta_y, slot_w, 13, LIGHT, &n.to_string());
            x += slot_w;
        }
        if action_w > 0 {
            let left = if split { (w - action_w) / 2 } else { x };

            self.center(
                left,
                if font == 16 { 4 } else { 5 },
                action_w,
                font,
                if color == MINT { 0xd7ff9d } else { color },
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
            self.role_label(3, 26, w - 6, key, tone);
        } else if role.is_some() {
            self.role_label(x, meta_y, inline, key, tone);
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
        self.resolve_marker(h);
        h
    }
}
