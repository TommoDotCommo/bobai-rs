//! Soft shapes for the marks drawn over the game table.
//!
//! Every shape is a distance to its edge, so curves stay smooth at any size and
//! glows cost nothing extra. Colours are 0xRRGGBB. Pixels hold their own alpha.

/// Marks on the table. These four stay apart with the common kinds of colour
/// blindness too, and every mark also differs in shape.
///
/// The next move glows like MechaBob's lenses. The game's own light on cards
/// that can be played is green, so the two never look alike.
pub const GO: u32 = 0x4cc4ff;
pub const LOSE: u32 = 0xff5f6e;
pub const TOUCH: u32 = 0xe4ecf6;
pub const RARE: u32 = 0xffc24d;
/// A fight that was won, and other good news.
pub const WON: u32 = 0x64e1be;
/// The dark behind small pictures.
pub const NIGHT: u32 = 0x0d1422;

/// Red, green, blue and alpha. Colour is already multiplied by alpha.
type Pixel = [f32; 4];

pub struct Ink {
    pub w: usize,
    pub h: usize,
    px: Vec<Pixel>,
}

/// Pictures small enough to read in the corner of an eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Two,
    Three,
    Coin,
    Hand,
    Bolt,
    Snow,
    Refresh,
    Up,
    Swap,
    Check,
    Shield,
    Skull,
    Note,
    Eye,
    Star,
    /// Three of a kind.
    Triple,
    /// Two players.
    Pair,
    Flag,
}

fn mix(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.)
}
/// How much of a pixel an edge at this distance covers.
fn edge(d: f32) -> f32 {
    (0.5 - d).clamp(0., 1.)
}
fn to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0. {
        0.
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0., 1.)
    };
    ((p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t), t)
}

impl Ink {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w: w.max(1),
            h: h.max(1),
            px: vec![[0.; 4]; w.max(1) * h.max(1)],
        }
    }
    fn blend(&mut self, x: usize, y: usize, c: [f32; 3], a: f32) {
        if a <= 0. {
            return;
        }
        let a = a.min(1.);
        let p = &mut self.px[y * self.w + x];
        for (v, c) in p.iter_mut().zip([c[0], c[1], c[2], 1.]) {
            *v = c * a + *v * (1. - a);
        }
    }
    /// Paint wherever `alpha` says so inside a box around the shape.
    fn paint(&mut self, area: [f32; 4], color: u32, alpha: impl Fn(f32, f32) -> f32) {
        let c = mix(color);
        let clip = |v: f32, max: usize| (v.max(0.) as usize).min(max);
        let (x0, x1) = (clip(area[0], self.w), clip(area[2].ceil() + 1., self.w));
        let (y0, y1) = (clip(area[1], self.h), clip(area[3].ceil() + 1., self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, c, alpha(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }
    /// Paint only the part of a box that lies near a line. Long arrows cover a
    /// large box and almost none of its pixels.
    fn paint_along(
        &mut self,
        area: [f32; 4],
        points: &[(f32, f32)],
        reach: f32,
        color: u32,
        alpha: impl Fn(f32, f32) -> f32,
    ) {
        const TILE: f32 = 24.;
        let (mut y, right, bottom) = (area[1].max(0.), self.w as f32, self.h as f32);
        while y < area[3].min(bottom) {
            let mut x = area[0].max(0.);
            while x < area[2].min(right) {
                let middle = (x + TILE / 2., y + TILE / 2.);
                let near = points
                    .windows(2)
                    .any(|p| to_segment(middle, p[0], p[1]).0 < reach + TILE);
                if near {
                    // Whole pixels, so neighbouring tiles never blend twice.
                    let c = mix(color);
                    let end = |v: f32, max: usize| ((v + TILE) as usize).min(max);
                    for j in y as usize..end(y, self.h) {
                        for i in x as usize..end(x, self.w) {
                            self.blend(i, j, c, alpha(i as f32 + 0.5, j as f32 + 0.5));
                        }
                    }
                }
                x = (x as usize) as f32 + TILE;
            }
            y = (y as usize) as f32 + TILE;
        }
    }
    /// A ring with a soft glow on both sides of it.
    pub fn ring(&mut self, at: (f32, f32), r: (f32, f32), width: f32, glow: f32, color: u32) {
        let far = r.0.max(r.1) + width + 3. * glow;
        let area = [at.0 - far, at.1 - far, at.0 + far, at.1 + far];
        self.paint(area, color, |x, y| {
            let (px, py) = (x - at.0, y - at.1);
            let f = (px / r.0).hypot(py / r.1);
            let slope = (px / (r.0 * r.0)).hypot(py / (r.1 * r.1));
            // First-order distance to an ellipse. Exact on the outline itself.
            let d = if slope < 1e-6 {
                r.0.min(r.1)
            } else {
                (f * (f - 1.) / slope).abs()
            } - width / 2.;
            let halo = if glow > 0. {
                0.5 * (-(d.max(0.) / glow).powi(2)).exp()
            } else {
                0.
            };
            edge(d).max(halo)
        });
    }
    pub fn disc(&mut self, at: (f32, f32), r: f32, color: u32, alpha: f32) {
        let area = [at.0 - r - 1., at.1 - r - 1., at.0 + r + 1., at.1 + r + 1.];
        self.paint(area, color, |x, y| {
            alpha * edge((x - at.0).hypot(y - at.1) - r)
        });
    }
    /// A filled oval.
    pub fn oval(&mut self, at: (f32, f32), r: (f32, f32), color: u32, alpha: f32) {
        let area = [at.0 - r.0, at.1 - r.1, at.0 + r.0, at.1 + r.1];
        self.paint(area, color, |x, y| {
            let f = ((x - at.0) / r.0).hypot((y - at.1) / r.1);
            alpha * edge((f - 1.) * r.0.min(r.1))
        });
    }
    /// A metal ring inside an oval, lit from above on the left.
    pub fn band(&mut self, at: (f32, f32), r: (f32, f32), width: f32, [light, dark]: [u32; 2]) {
        let (light, dark) = (mix(light), mix(dark));
        let clip = |v: f32, max: usize| (v.max(0.) as usize).min(max);
        for y in clip(at.1 - r.1 - 1., self.h)..clip(at.1 + r.1 + 2., self.h) {
            for x in clip(at.0 - r.0 - 1., self.w)..clip(at.0 + r.0 + 2., self.w) {
                let (px, py) = (x as f32 + 0.5 - at.0, y as f32 + 0.5 - at.1);
                let (u, v) = (px / r.0, py / r.1);
                let far = u.hypot(v).max(1e-3);
                // Distance inward from the outer edge, along the ray.
                let depth = (1. - far) * px.hypot(py) / far;
                let a = edge(-depth) * edge(depth - width);
                if a <= 0. {
                    continue;
                }
                let lit = 0.5 - 0.5 * (v * 0.86 + u * 0.5) / far;
                let t = (0.12 + 0.88 * lit) * (0.75 + 0.25 * (depth / width).clamp(0., 1.));
                let c = std::array::from_fn(|i| dark[i] + (light[i] - dark[i]) * t);
                self.blend(x, y, c, a);
            }
        }
    }
    /// Rounded box from its left, top, width and height.
    pub fn plate(&mut self, [x, y, w, h]: [f32; 4], r: f32, color: u32, alpha: f32) {
        let r = r.min(w / 2.).min(h / 2.);
        self.paint([x - 1., y - 1., x + w + 1., y + h + 1.], color, |px, py| {
            let dx = (px - x - w / 2.).abs() - w / 2. + r;
            let dy = (py - y - h / 2.).abs() - h / 2. + r;
            let d = dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - r;
            alpha * edge(d)
        });
    }
    /// Joined lines with round ends.
    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: u32) {
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for p in points {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        self.paint(
            [lo.0 - width, lo.1 - width, hi.0 + width, hi.1 + width],
            color,
            |x, y| {
                let d = points
                    .windows(2)
                    .map(|p| to_segment((x, y), p[0], p[1]).0)
                    .fold(f32::MAX, f32::min);
                edge(d - width / 2.)
            },
        );
    }
    /// A solid shape with straight sides, listed in order around it.
    pub fn solid(&mut self, points: &[(f32, f32)], color: u32) {
        let far = |f: fn(f32, f32) -> f32, i: usize, start: f32| {
            points.iter().map(|p| [p.0, p.1][i]).fold(start, f)
        };
        let area = [
            far(f32::min, 0, f32::MAX) - 1.,
            far(f32::min, 1, f32::MAX) - 1.,
            far(f32::max, 0, f32::MIN) + 1.,
            far(f32::max, 1, f32::MIN) + 1.,
        ];
        self.paint(area, color, |x, y| {
            let mut d = f32::MAX;
            let mut inside = false;
            for (i, &a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                d = d.min(to_segment((x, y), a, b).0);
                if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
            }
            edge(if inside { -d } else { d })
        });
    }
    /// A bent arrow that starts faint and thin and ends bold, so its direction
    /// reads without looking for the head.
    pub fn arrow(
        &mut self,
        from: (f32, f32),
        bend: (f32, f32),
        to: (f32, f32),
        width: f32,
        color: u32,
    ) {
        let curve = |t: f32| {
            let u = 1. - t;
            let axis = |a: f32, b: f32, c: f32| u * u * a + 2. * u * t * b + t * t * c;
            (axis(from.0, bend.0, to.0), axis(from.1, bend.1, to.1))
        };
        let (dx, dy) = (to.0 - bend.0, to.1 - bend.1);
        let len = dx.hypot(dy).max(1e-3);
        let (dx, dy) = (dx / len, dy / len);
        let head = width * 2.6;
        // Stop the shaft inside the head.
        const N: usize = 28;
        let points: Vec<_> = (0..=N).map(|i| curve(i as f32 / N as f32)).collect();
        let reach = head * 0.7;
        let (mut lo, mut hi) = (from, from);
        for p in &points {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        let glow = width * 1.1;
        let pad = head + 3. * glow;
        let area = [lo.0 - pad, lo.1 - pad, hi.0 + pad, hi.1 + pad];
        let tip = to;
        let base = (to.0 - dx * head, to.1 - dy * head);
        self.paint_along(area, &points, pad, color, |x, y| {
            let (mut best, mut at) = (f32::MAX, 0.);
            for (i, p) in points.windows(2).enumerate() {
                let (d, t) = to_segment((x, y), p[0], p[1]);
                let along = (i as f32 + t) / N as f32;
                if d < best {
                    (best, at) = (d, along);
                }
            }
            let past = (x - tip.0) * dx + (y - tip.1) * dy + reach;
            let shaft = best - width * (0.25 + 0.25 * at);
            // Distance to the triangle along and across the arrow's direction.
            let along = (x - base.0) * dx + (y - base.1) * dy;
            let across = ((x - base.0) * dy - (y - base.1) * dx).abs();
            let side = head * 0.82;
            let slant = (across * head + along * side - side * head) / head.hypot(side);
            let point = slant.max(-along);
            let strength = 0.2 + 0.8 * at;
            let shaft = if past > 0. { f32::MAX } else { shaft };
            let halo = 0.35 * (-(shaft.min(point).max(0.) / glow).powi(2)).exp();
            edge(point).max(strength * edge(shaft).max(halo))
        });
    }
    /// A small picture inside a square of the given size.
    pub fn glyph(&mut self, glyph: Glyph, at: (f32, f32), size: f32, color: u32) {
        let k = size / 20.;
        let p = |x: f32, y: f32| (at.0 + x * k, at.1 + y * k);
        let pen = 2.3 * k;
        let arc = |r: f32, from: f32, to: f32| -> Vec<(f32, f32)> {
            (0..=16)
                .map(|i| {
                    let a = (from + (to - from) * i as f32 / 16.).to_radians();
                    p(r * a.cos(), r * a.sin())
                })
                .collect()
        };
        match glyph {
            Glyph::Two => {
                let mut points: Vec<_> = (0..=10)
                    .map(|i| {
                        let a = (-170. + 200. * i as f32 / 10.).to_radians();
                        p(4.4 * a.cos(), -3. + 4.2 * a.sin())
                    })
                    .collect();
                points.extend([p(-4.6, 7.), p(4.8, 7.)]);
                self.line(&points, pen, color);
            }
            Glyph::Three => {
                for (y, from, to) in [(-3.6, -160., 90.), (3.6, -90., 160.)] {
                    let points: Vec<_> = (0..=10)
                        .map(|i| {
                            let a = (from + (to - from) * i as f32 / 10.0_f32).to_radians();
                            p(4.2 * a.cos(), y + 3.6 * a.sin())
                        })
                        .collect();
                    self.line(&points, pen, color);
                }
            }
            Glyph::Coin => {
                self.disc(at, 8. * k, color, 1.);
                self.ring(at, (5.2 * k, 5.2 * k), 1.4 * k, 0., 0x3f3427);
            }
            Glyph::Hand => {
                let tilt = |x: f32, y: f32| p(x * 0.96 - y * 0.26, x * 0.26 + y * 0.96);
                let card = |x: f32| {
                    [
                        tilt(x - 4.5, -6.5),
                        tilt(x + 4.5, -6.5),
                        tilt(x + 4.5, 6.5),
                        tilt(x - 4.5, 6.5),
                        tilt(x - 4.5, -6.5),
                    ]
                };
                self.line(&card(2.4), 1.8 * k, color);
                let front = card(-2.4);
                self.solid(&front[..4], color);
            }
            Glyph::Bolt => self.solid(
                &[
                    p(2.5, -9.),
                    p(-6., 1.6),
                    p(-0.8, 1.6),
                    p(-2.5, 9.),
                    p(6., -2.2),
                    p(0.8, -2.2),
                ],
                color,
            ),
            Glyph::Snow => {
                for i in 0..3 {
                    let a = (30. + 60. * i as f32).to_radians();
                    let (c, s) = (a.cos() * 8., a.sin() * 8.);
                    self.line(&[p(-c, -s), p(c, s)], 1.8 * k, color);
                    for end in [1., -1.] {
                        let (x, y) = (c * end * 0.62, s * end * 0.62);
                        for turn in [50f32, -50.] {
                            let b = a + turn.to_radians();
                            let tip = p(x + b.cos() * 3.4 * end, y + b.sin() * 3.4 * end);
                            self.line(&[p(x, y), tip], 1.5 * k, color);
                        }
                    }
                }
            }
            Glyph::Refresh => {
                self.line(&arc(6.4, -60., 215.), pen, color);
                self.solid(&[p(-0.6, -9.6), p(8.4, -6.4), p(1.6, -0.6)], color);
            }
            Glyph::Up => {
                self.solid(&[p(0., -8.5), p(7.5, 0.5), p(-7.5, 0.5)], color);
                self.line(&[p(0., -1.), p(0., 7.)], 4.4 * k, color);
            }
            Glyph::Swap => {
                for (y, side) in [(-3.6, 1.), (3.6, -1.)] {
                    self.line(&[p(-7. * side, y), p(3. * side, y)], 2.2 * k, color);
                    self.solid(
                        &[
                            p(8.5 * side, y),
                            p(2.5 * side, y - 4.2),
                            p(2.5 * side, y + 4.2),
                        ],
                        color,
                    );
                }
            }
            Glyph::Check => {
                self.line(&[p(-6.5, 0.5), p(-1.8, 5.2), p(7., -5.2)], 3. * k, color);
            }
            Glyph::Shield => self.solid(
                &[
                    p(0., -8.8),
                    p(7.2, -6.),
                    p(6.6, 2.),
                    p(3.6, 6.4),
                    p(0., 9.),
                    p(-3.6, 6.4),
                    p(-6.6, 2.),
                    p(-7.2, -6.),
                ],
                color,
            ),
            Glyph::Skull => {
                self.disc(p(0., -1.6), 7. * k, color, 1.);
                self.plate(
                    [at.0 - 4. * k, at.1 + 2. * k, 8. * k, 6.4 * k],
                    1.6 * k,
                    color,
                    1.,
                );
                for x in [-2.9, 2.9] {
                    self.disc(p(x, -1.), 2.1 * k, 0x2a1420, 1.);
                }
                self.line(&[p(0., 5.), p(0., 8.)], 1.2 * k, 0x2a1420);
            }
            Glyph::Pair => {
                for x in [-4.4, 4.4] {
                    self.disc(p(x, -4.2), 2.9 * k, color, 1.);
                    let shoulders = [
                        p(x - 3.9, 7.4),
                        p(x - 3.5, 2.6),
                        p(x - 1.8, 0.4),
                        p(x + 1.8, 0.4),
                        p(x + 3.5, 2.6),
                        p(x + 3.9, 7.4),
                    ];
                    self.solid(&shoulders, color);
                }
            }
            Glyph::Note => {
                self.line(&[p(-5.5, 6.), p(4.5, -4.)], 4.6 * k, color);
                self.solid(&[p(-8.6, 9.), p(-7.4, 4.2), p(-3.8, 7.8)], color);
                self.line(&[p(5.6, -5.2), p(6.4, -6.)], 4.6 * k, color);
            }
            Glyph::Flag => {
                self.line(&[p(-5., -8.), p(-5., 8.6)], 2.2 * k, color);
                self.solid(&[p(-5., -8.6), p(8., -4.), p(-5., 0.8)], color);
            }
            Glyph::Star => {
                let points: Vec<_> = (0..10)
                    .map(|i| {
                        let a = (-90. + 36. * i as f32).to_radians();
                        let r = if i % 2 == 0 { 9.4 } else { 4.2 };
                        p(r * a.cos(), r * a.sin() + 0.6)
                    })
                    .collect();
                self.solid(&points, color);
            }
            Glyph::Triple => {
                for (x, y) in [(0., -4.8), (-5.2, 4.2), (5.2, 4.2)] {
                    self.disc(p(x, y), 4.1 * k, color, 1.);
                }
            }
            Glyph::Eye => {
                let lid = |up: f32| -> Vec<_> {
                    (0..=12)
                        .map(|i| {
                            let x = -8.5 + 17. * i as f32 / 12.;
                            p(x, up * 5.4 * (1. - (x / 8.5).powi(2)))
                        })
                        .collect()
                };
                self.line(&lid(-1.), 1.9 * k, color);
                self.line(&lid(1.), 1.9 * k, color);
                self.disc(at, 2.9 * k, color, 1.);
            }
        }
    }
    /// Draw a picture through an oval window. Pixels are straight RGBA rows.
    pub fn portrait(
        &mut self,
        at: (f32, f32),
        r: (f32, f32),
        picture: (&[u8], usize, usize),
        alpha: f32,
    ) {
        let (data, w, h) = picture;
        if w == 0 || h == 0 || data.len() < w * h * 4 {
            return;
        }
        for y in (at.1 - r.1).max(0.) as usize..((at.1 + r.1).ceil().max(0.) as usize).min(self.h) {
            for x in
                (at.0 - r.0).max(0.) as usize..((at.0 + r.0).ceil().max(0.) as usize).min(self.w)
            {
                let (u, v) = ((x as f32 + 0.5 - at.0) / r.0, (y as f32 + 0.5 - at.1) / r.1);
                let cover = edge((u.hypot(v) - 1.) * r.0.min(r.1));
                if cover <= 0. {
                    continue;
                }
                // Nine samples, or small portraits of large pictures sparkle.
                let mut sum = [0.; 4];
                for n in 0..9 {
                    let part = |n: i32| (n - 1) as f32 / 3.;
                    let (u, v) = (u + part(n % 3) / r.0, v + part(n / 3) / r.1);
                    let i = (((u + 1.) / 2. * w as f32) as usize).min(w - 1);
                    let j = (((v + 1.) / 2. * h as f32) as usize).min(h - 1);
                    for (s, p) in sum.iter_mut().zip(&data[(j * w + i) * 4..][..4]) {
                        *s += f32::from(*p) / (9. * 255.);
                    }
                }
                let c = [sum[0], sum[1], sum[2]];
                self.blend(x, y, c, cover * alpha * sum[3]);
            }
        }
    }
    /// Blue, green, red and alpha bytes, the order Windows expects.
    pub fn bgra(&self) -> Vec<u32> {
        let byte = |v: f32| (v * 255. + 0.5) as u32;
        self.px
            .iter()
            .map(|&[r, g, b, a]| byte(a) << 24 | byte(r) << 16 | byte(g) << 8 | byte(b))
            .collect()
    }
    /// Straight RGBA bytes for saving a picture.
    pub fn rgba(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|&[r, g, b, a]| {
                let v = |c: f32| {
                    if a > 0. {
                        (c / a * 255. + 0.5) as u8
                    } else {
                        0
                    }
                };
                [v(r), v(g), v(b), (a * 255. + 0.5) as u8]
            })
            .collect()
    }
    /// Alpha at one pixel, from 0 to 1.
    pub fn alpha(&self, x: usize, y: usize) -> f32 {
        self.px.get(y * self.w + x).map_or(0., |p| p[3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Glyph; 17] = [
        Glyph::Flag,
        Glyph::Two,
        Glyph::Three,
        Glyph::Coin,
        Glyph::Hand,
        Glyph::Bolt,
        Glyph::Snow,
        Glyph::Refresh,
        Glyph::Up,
        Glyph::Swap,
        Glyph::Check,
        Glyph::Shield,
        Glyph::Skull,
        Glyph::Note,
        Glyph::Eye,
        Glyph::Star,
        Glyph::Triple,
    ];
    #[test]
    fn a_ring_is_solid_on_its_line_and_clear_in_the_middle() {
        let mut ink = Ink::new(200, 240);
        ink.ring((100., 120.), (60., 80.), 6., 5., 0x64e1be);
        for (x, y) in [(160, 120), (40, 120), (100, 40), (100, 200)] {
            assert!(ink.alpha(x, y) > 0.95, "{x},{y}");
        }
        assert!(ink.alpha(100, 120) < 0.01);
        assert!(ink.alpha(2, 2) < 0.01);
    }
    #[test]
    fn an_arrow_grows_stronger_toward_its_tip() {
        let mut ink = Ink::new(300, 120);
        ink.arrow((20., 60.), (150., 60.), (280., 60.), 8., 0xffffff);
        assert!(ink.alpha(30, 60) < 0.5);
        assert!(ink.alpha(200, 60) > ink.alpha(80, 60));
        assert!(ink.alpha(270, 60) > 0.95);
        // The head is wider than the shaft.
        assert!(ink.alpha(263, 70) > 0.9 && ink.alpha(200, 72) < 0.5);
    }
    #[test]
    fn glyphs_stay_inside_their_square_and_leave_ink() {
        for g in ALL {
            let mut ink = Ink::new(60, 60);
            ink.glyph(g, (30., 30.), 30., 0xffffff);
            let filled = (0..60 * 60)
                .filter(|i| ink.alpha(i % 60, i / 60) > 0.5)
                .count();
            assert!((60..900).contains(&filled), "{g:?} {filled}");
            assert!(
                (0..60).all(|i| ink.alpha(i, 5) + ink.alpha(i, 54) + ink.alpha(5, i) < 0.5),
                "{g:?} spills"
            );
        }
    }
    #[test]
    fn colour_never_exceeds_alpha() {
        let mut ink = Ink::new(80, 80);
        ink.disc((40., 40.), 30., 0xffffff, 0.5);
        ink.ring((40., 40.), (30., 30.), 3., 4., 0x64e1be);
        for p in ink.bgra() {
            let [b, g, r, a] = p.to_le_bytes();
            assert!(b <= a && g <= a && r <= a);
        }
    }
    #[test]
    fn a_portrait_keeps_to_its_oval() {
        let mut ink = Ink::new(60, 80);
        let picture = vec![200u8; 10 * 10 * 4];
        ink.portrait((30., 40.), (20., 30.), (&picture, 10, 10), 1.);
        assert!(ink.alpha(30, 40) > 0.7);
        assert_eq!(ink.alpha(11, 11), 0.);
        ink.portrait((30., 40.), (20., 30.), (&[], 10, 10), 1.);
    }
}
