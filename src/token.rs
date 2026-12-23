//! Cards the way they stand on the game's table, and the table under them.
use super::*;
use egui::{
    Align2, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
    epaint::{EllipseShape, Vertex},
    pos2,
};

/// Warm wood, from the light edge down to the shadow.
pub(super) const WOOD: [Color; 3] = [
    Color::from_rgb(122, 74, 48),
    Color::from_rgb(78, 45, 38),
    Color::from_rgb(47, 28, 33),
];
const CLOTH: Color = Color::from_rgb(44, 29, 53);
const SHADE: Color = Color::from_rgb(24, 15, 33);
const GOLD: [Color; 2] = [Color::from_rgb(255, 228, 146), Color::from_rgb(150, 92, 24)];
pub(super) const IRON: [Color; 2] = [Color::from_rgb(200, 192, 204), Color::from_rgb(74, 64, 84)];
const ARCANE: [Color; 2] = [Color::from_rgb(206, 178, 240), Color::from_rgb(82, 58, 122)];
const SIDES: usize = 56;

fn mix(a: Color, b: Color, t: f32) -> Color {
    a.lerp_to_gamma(b, t.clamp(0., 1.))
}
fn around(c: Pos2, r: Vec2, i: usize) -> (Pos2, Vec2) {
    let a = std::f32::consts::TAU * i as f32 / SIDES as f32;
    let n = vec2(a.cos(), a.sin());
    (c + vec2(n.x * r.x, n.y * r.y), n)
}
fn plain(pos: Pos2, color: Color) -> Vertex {
    Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color,
    }
}
/// A flat area with its own color at the top and the bottom.
pub(super) fn fade(p: &egui::Painter, r: Rect, top: Color, bottom: Color) {
    let mut m = Mesh::default();
    for (pos, c) in [
        (r.left_top(), top),
        (r.right_top(), top),
        (r.left_bottom(), bottom),
        (r.right_bottom(), bottom),
    ] {
        m.vertices.push(plain(pos, c));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
}
/// The same, from left to right.
pub(super) fn sweep(p: &egui::Painter, r: Rect, left: Color, right: Color) {
    let mut m = Mesh::default();
    for (pos, c) in [
        (r.left_top(), left),
        (r.right_top(), right),
        (r.left_bottom(), left),
        (r.right_bottom(), right),
    ] {
        m.vertices.push(plain(pos, c));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
}
/// Soft light that is strongest in the middle.
pub(super) fn glow(p: &egui::Painter, c: Pos2, r: Vec2, color: Color) {
    let mut m = Mesh::default();
    m.vertices.push(plain(c, color));
    for part in [0.5, 1.] {
        let edge = if part < 1. {
            color.gamma_multiply(0.36)
        } else {
            Color::TRANSPARENT
        };
        for i in 0..SIDES {
            m.vertices.push(plain(around(c, r * part, i).0, edge));
        }
    }
    let n = SIDES as u32;
    for i in 0..n {
        let next = (i + 1) % n;
        m.add_triangle(0, 1 + i, 1 + next);
        m.add_triangle(1 + i, 1 + next, 1 + n + i);
        m.add_triangle(1 + next, 1 + n + i, 1 + n + next);
    }
    p.add(Shape::mesh(m));
}
/// A metal band between two ovals, lit from above.
fn band(p: &egui::Painter, c: Pos2, out: Vec2, wide: f32, [light, dark]: [Color; 2]) {
    let inner = out - Vec2::splat(wide);
    let mut m = Mesh::default();
    for i in 0..=SIDES {
        let (a, n) = around(c, out, i % SIDES);
        let (b, _) = around(c, inner, i % SIDES);
        let lit = 0.5 - 0.5 * (n.y * 0.86 + n.x * 0.5);
        m.vertices.push(plain(a, mix(dark, light, lit * 0.9)));
        m.vertices
            .push(plain(b, mix(dark, light, 0.25 + lit * 0.75)));
        if i > 0 {
            let k = 2 * i as u32;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(m));
    let line = Stroke::new(1.2_f32, mix(dark, Color::BLACK, 0.55));
    p.add(EllipseShape::stroke(c, out, line));
    p.add(EllipseShape::stroke(c, inner, line));
}
/// White numbers that stay readable on any picture.
pub(super) fn carved(p: &egui::Painter, at: Pos2, text: &str, size: f32, color: Color) {
    let g = p.layout_no_wrap(text.into(), bold(size), color);
    let at = at - g.size() / 2.;
    let d = (size * 0.075).clamp(0.8, 1.8);
    let dark = Color::from_rgba_unmultiplied(20, 8, 18, 230);
    for (x, y) in [
        (-1., 0.),
        (1., 0.),
        (0., -1.),
        (0., 1.),
        (-0.7, -0.7),
        (0.7, -0.7),
        (-0.7, 0.7),
        (0.7, 0.7),
    ] {
        p.galley_with_override_text_color(at + vec2(x, y) * d, g.clone(), dark);
    }
    p.galley(at, g, color);
}
pub(super) const ATTACK: Color = Color::from_rgb(196, 128, 32);
pub(super) const HEALTH: Color = Color::from_rgb(190, 38, 52);
/// Attack or health in its own gem. Wide numbers stretch it, up to a limit.
pub(super) fn gem(p: &egui::Painter, at: Pos2, r: f32, n: i32, fill: Color) {
    let text = short(n);
    let full = r * 1.42;
    let w = p.layout_no_wrap(text.clone(), bold(full), CREAM).size().x;
    let size = full * (r * 2.1 / w).min(1.);
    let half = vec2(r.max(w * size / full / 2. + r * 0.3), r);
    let shape = Rect::from_center_size(at, half * 2.);
    let dark = mix(fill, Color::BLACK, 0.62);
    p.rect_filled(shape.expand(1.4), r + 1.4, dark);
    p.rect_filled(shape, r, fill);
    let shine = Rect::from_center_size(at - vec2(0., r * 0.42), vec2(half.x * 1.35, r * 0.62));
    p.rect_filled(
        shine,
        r * 0.3,
        Color::from_rgba_unmultiplied(255, 255, 255, 46),
    );
    carved(p, at, &text, size, Color::WHITE);
}
/// Late boards reach five digits.
fn short(n: i32) -> String {
    match n {
        10_000.. => format!("{}k", n / 1000),
        _ => n.to_string(),
    }
}
/// The tavern tier on a small brass shield.
pub(super) fn tier(p: &egui::Painter, at: Pos2, r: f32, n: i32) {
    let shield = |k: f32| {
        [
            (-0.92, -0.9),
            (0.92, -0.9),
            (0.92, 0.32),
            (0., 1.12),
            (-0.92, 0.32),
        ]
        .map(|(x, y)| at + vec2(x, y) * r * k)
        .to_vec()
    };
    p.add(Shape::convex_polygon(
        shield(1.2),
        Color::from_rgb(58, 34, 20),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        shield(1.),
        Color::from_rgb(124, 46, 128),
        Stroke::new(1.3_f32, GOLD[0]),
    ));
    carved(p, at - vec2(0., r * 0.04), &n.to_string(), r * 1.4, CREAM);
}
/// What stands out about one card on the table.
#[derive(Clone, Copy, Default)]
pub(super) struct Look<'a> {
    pub hot: bool,
    /// Who chose it, or what a drag can hit.
    pub ring: Option<Color>,
    pub label: Option<&'a str>,
    /// Out of reach right now.
    pub dim: bool,
}
impl Art {
    /// A picture cut to an oval. The band around it hides the edge.
    pub(super) fn oval(&mut self, ui: &Panel, id: &str, c: Pos2, r: Vec2) -> bool {
        let Some(t) = self.texture(ui.ctx(), id) else {
            return false;
        };
        let shape = r.y / r.x.max(1.);
        let uv = if t.size()[0] == t.size()[1] {
            // A hero is a square painting without a frame.
            let wide = 0.70_f32.min(0.94 / shape);
            Rect::from_center_size(
                pos2(0.47, 0.03 + wide * shape / 2.),
                vec2(wide, wide * shape),
            )
        } else {
            // The painting inside the card's own oval.
            let wide = (118. / 256.) * (1.25 / shape).min(1.);
            let tall = wide * shape * 256. / 388.;
            Rect::from_center_size(pos2(0.512, 0.292), vec2(wide, tall))
        };
        let mut m = Mesh::with_texture(t.id());
        let at = |pos: Pos2| {
            let k = (pos - c) / (r * 2.);
            uv.center() + vec2(k.x * uv.width(), k.y * uv.height())
        };
        m.vertices.push(Vertex {
            pos: c,
            uv: at(c),
            color: Color::WHITE,
        });
        for i in 0..SIDES {
            let pos = around(c, r, i).0;
            m.vertices.push(Vertex {
                pos,
                uv: at(pos),
                color: Color::from_gray(205),
            });
        }
        let n = SIDES as u32;
        for i in 0..n {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        ui.painter().add(Shape::mesh(m));
        true
    }
    /// A round or oval picture in a metal ring, for heroes and small boards.
    pub(super) fn medal(&mut self, ui: &Panel, id: &str, c: Pos2, r: Vec2, golden: bool) -> bool {
        let wide = (r.x * 0.13).clamp(1.8, 5.);
        let p = ui.painter();
        p.add(EllipseShape::filled(
            c + vec2(0., r.y * 0.09),
            r + Vec2::splat(1.5),
            Color::from_black_alpha(110),
        ));
        p.add(EllipseShape::filled(c, r, SHADE));
        let found = self.oval(ui, id, c, r - Vec2::splat(wide * 0.6));
        band(ui.painter(), c, r, wide, if golden { GOLD } else { IRON });
        found
    }
    /// One minion as it stands on the board.
    fn minion(&mut self, ui: &Panel, c: &Card, area: Rect, look: Look) {
        // Leave room for the gems that hang over the frame.
        let high = area.height() - 6.;
        let ry = (high / 2.).min(area.width() * 0.545);
        let r = vec2(ry * 0.77, ry);
        let at = area.center() - vec2(0., if look.hot { 2. } else { 0. });
        let metal = if c.golden { GOLD } else { IRON };
        let p = ui.painter();
        p.add(EllipseShape::filled(
            area.center() + vec2(0., r.y * 0.13),
            r * 1.04,
            Color::from_black_alpha(120),
        ));
        if let Some(color) = look.ring {
            for (more, alpha) in [(9., 0.16), (6., 0.32)] {
                p.add(EllipseShape::filled(
                    at,
                    r + Vec2::splat(more),
                    color.gamma_multiply(alpha),
                ));
            }
        }
        if c.taunt {
            let shield = [
                (-1.12, -0.74),
                (-0.6, -1.03),
                (0., -1.12),
                (0.6, -1.03),
                (1.12, -0.74),
                (1.14, 0.18),
                (0.94, 0.66),
                (0.52, 1.),
                (0., 1.14),
                (-0.52, 1.),
                (-0.94, 0.66),
                (-1.14, 0.18),
            ];
            let points = |k: f32| {
                shield
                    .map(|(x, y)| at + vec2(x * r.x, y * r.y) * k)
                    .to_vec()
            };
            p.add(Shape::convex_polygon(
                points(1.02),
                mix(metal[1], Color::BLACK, 0.5),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                points(0.985),
                mix(metal[1], metal[0], 0.32),
                Stroke::new(1.4_f32, mix(metal[1], metal[0], 0.8)),
            ));
        }
        p.add(EllipseShape::filled(at, r, SHADE));
        let wide = (r.x * 0.12).clamp(2.4, 6.);
        self.oval(ui, &c.card_id, at, r - Vec2::splat(wide * 0.6));
        let p = ui.painter();
        if c.frozen {
            p.add(EllipseShape::filled(
                at,
                r - Vec2::splat(wide),
                Color::from_rgba_unmultiplied(120, 200, 255, 74),
            ));
        }
        band(p, at, r, wide, metal);
        if let Some(color) = look.ring {
            p.add(EllipseShape::stroke(
                at,
                r + Vec2::splat(2.6),
                Stroke::new(3.0_f32, color),
            ));
        } else if look.hot {
            p.add(EllipseShape::stroke(
                at,
                r + Vec2::splat(2.),
                Stroke::new(1.6_f32, CREAM),
            ));
        }
        if c.reborn {
            // Ghost light along the lower edge.
            let arc = |k: f32| {
                (0..=20)
                    .map(|i| {
                        let a = std::f32::consts::PI * (0.12 + 0.76 * i as f32 / 20.);
                        at + vec2(a.cos() * r.x, a.sin() * r.y) * k
                    })
                    .collect::<Vec<_>>()
            };
            for (k, w, alpha) in [(1., 9_f32, 60), (0.98, 4.5, 130), (0.97, 1.8, 255)] {
                p.add(Shape::line(
                    arc(k),
                    Stroke::new(w, Color::from_rgba_unmultiplied(130, 214, 255, alpha)),
                ));
            }
        }
        if c.windfury {
            for side in [-1., 1.] {
                for (k, w) in [(1.12, 2.2_f32), (1.24, 1.4)] {
                    let line = (0..=8)
                        .map(|i| {
                            let a = -0.55 + 0.7 * i as f32 / 8.;
                            at + vec2(side * a.cos() * r.x, a.sin() * r.y) * k
                        })
                        .collect::<Vec<_>>();
                    p.add(Shape::line(
                        line,
                        Stroke::new(w, Color::from_rgba_unmultiplied(226, 240, 255, 190)),
                    ));
                }
            }
        }
        if c.divine_shield {
            // A bubble: clear in the middle, bright at its skin.
            let dome = r * 1.09;
            let mut m = Mesh::default();
            for part in [0.74, 1.] {
                let skin = if part < 1. {
                    Color::TRANSPARENT
                } else {
                    Color::from_rgba_unmultiplied(255, 222, 110, 120)
                };
                for i in 0..SIDES {
                    m.vertices.push(plain(around(at, dome * part, i).0, skin));
                }
            }
            let n = SIDES as u32;
            for i in 0..n {
                let next = (i + 1) % n;
                m.add_triangle(i, next, n + i);
                m.add_triangle(next, n + i, n + next);
            }
            p.add(Shape::mesh(m));
            p.add(EllipseShape::stroke(
                at,
                dome,
                Stroke::new(2.2_f32, Color::from_rgb(255, 238, 168)),
            ));
        }
        if look.dim {
            p.add(EllipseShape::filled(
                at,
                r * 1.1,
                SHADE.gamma_multiply(0.62),
            ));
        }
        let size = (r.x * 0.30).clamp(7., 17.);
        if c.venomous || c.poisonous {
            let drop = at + vec2(0., r.y * 0.98);
            let k = size * 0.62;
            p.circle_filled(drop, k + 1.6, Color::from_rgb(18, 52, 22));
            p.circle_filled(drop, k, Color::from_rgb(104, 214, 78));
            p.circle_filled(
                drop - vec2(k * 0.3, k * 0.34),
                k * 0.28,
                Color::from_rgb(226, 255, 210),
            );
        }
        let low = at.y + r.y * 0.76;
        gem(p, pos2(at.x - r.x * 0.84, low), size, c.attack, ATTACK);
        gem(p, pos2(at.x + r.x * 0.84, low), size, c.health, HEALTH);
        if c.tier > 0 && size > 8. {
            tier(p, at + vec2(-r.x * 0.74, -r.y * 0.72), size * 0.72, c.tier);
        }
    }
    /// A tavern spell in its square window, or a hero under an arch.
    fn window(&mut self, ui: &Panel, c: &Card, area: Rect, look: Look) {
        let hero = c.card_type == "HERO";
        let high = area.height() - 8.;
        let wide = (area.width() * 0.80).min(high * if hero { 0.80 } else { 0.92 });
        let r = Rect::from_center_size(
            area.center() - vec2(0., if look.hot { 2. } else { 0. }),
            vec2(wide, high.min(wide * if hero { 1.25 } else { 1.12 })),
        );
        self.frame(ui, &c.card_id, r, hero, look);
        if c.frozen {
            let tint = Color::from_rgba_unmultiplied(120, 200, 255, 60);
            ui.painter().rect_filled(r, arch(r, hero), tint);
        }
        let p = ui.painter();
        let size = (r.width() * 0.15).clamp(7., 15.);
        // A price of its own only while the spell still costs something.
        if !hero && c.cost >= 0 {
            coin(p, r.left_top() + vec2(size * 0.4, size * 0.5), size, c.cost);
        }
        if c.tier > 0 && size > 8. {
            tier(
                p,
                r.right_top() + vec2(-size * 0.4, size * 0.5),
                size * 0.72,
                c.tier,
            );
        }
    }
    /// The picture of a spell or hero in a metal frame.
    pub(super) fn frame(&mut self, ui: &Panel, id: &str, r: Rect, hero: bool, look: Look) {
        let round = arch(r, hero);
        let metal = if hero { GOLD } else { ARCANE };
        let p = ui.painter();
        p.rect_filled(
            r.translate(vec2(0., 5.)).expand(1.),
            round,
            Color::from_black_alpha(120),
        );
        if let Some(color) = look.ring {
            for (more, alpha) in [(9., 0.16), (6., 0.32)] {
                p.rect_filled(r.expand(more), round, color.gamma_multiply(alpha));
            }
        }
        p.rect_filled(r, round, SHADE);
        if let Some(t) = self.texture(ui.ctx(), id) {
            let shape = r.height() / r.width();
            let uv = if t.size()[0] == t.size()[1] {
                let w = 0.76_f32.min(0.96 / shape);
                Rect::from_min_size(pos2(0.47 - w / 2., 0.02), vec2(w, w * shape))
            } else {
                let h = 106. / 388.;
                let w = h * 388. / 256. / shape;
                Rect::from_center_size(pos2(0.53, 0.312), vec2(w, h))
            };
            egui::Image::new(t)
                .uv(uv)
                .corner_radius(round)
                .paint_at(ui, r);
        }
        let p = ui.painter();
        if look.dim {
            p.rect_filled(r, round, SHADE.gamma_multiply(0.62));
        }
        let line = (r.width() * 0.05).clamp(2.4, 5.);
        for (grow, wide, color) in [
            (0., line + 1.6, mix(metal[1], Color::BLACK, 0.6)),
            (0., line, mix(metal[1], metal[0], 0.5)),
            (line * 0.2, 1., metal[0]),
        ] {
            p.rect_stroke(
                r.expand(grow),
                round,
                Stroke::new(wide, color),
                StrokeKind::Middle,
            );
        }
        let around = match look.ring {
            Some(color) => Some((3_f32, color)),
            None if look.hot => Some((1.6_f32, CREAM)),
            None => None,
        };
        if let Some((wide, color)) = around {
            p.rect_stroke(
                r.expand(line * 0.5 + 0.5),
                round,
                Stroke::new(wide, color),
                StrokeKind::Outside,
            );
        }
    }
    /// The whole printed card without the empty edge of its picture.
    pub(super) fn printed(&mut self, ui: &Panel, id: &str, r: Rect) -> bool {
        let Some(t) = self.texture(ui.ctx(), id) else {
            return false;
        };
        let uv = Rect::from_min_max(pos2(0.04, 0.02), pos2(0.97, 0.895));
        egui::Image::new(t).uv(uv).paint_at(ui, r);
        true
    }
    /// Any card without its name.
    pub(super) fn stand(&mut self, ui: &Panel, c: &Card, area: Rect, look: Look) {
        if c.minion() {
            self.minion(ui, c, area, look);
        } else {
            self.window(ui, c, area, look);
        }
    }
    /// Any card in the space of one tile: the figure above, its name below.
    pub(super) fn figure(&mut self, ui: &Panel, c: &Card, r: Rect, look: Look) {
        let named = r.width() >= 50.;
        let below = if named { 19. } else { 0. };
        self.stand(
            ui,
            c,
            Rect::from_min_max(r.min, r.max - vec2(0., below)),
            look,
        );
        let p = ui.painter();
        if named {
            let font = FontId::proportional(12.5);
            p.text(
                pos2(r.center().x, r.bottom() - 7.),
                Align2::CENTER_CENTER,
                fit(ui, &c.name, font.clone(), r.width() + 2.),
                font,
                match (look.dim, c.golden) {
                    (true, _) => MUTED,
                    (_, true) => HONEY,
                    _ => CREAM,
                },
            );
        }
        if let Some((text, color)) = look.label.zip(look.ring) {
            let font = display(13.5);
            let g = p.layout_no_wrap(text.into(), font, INK);
            let pill =
                Rect::from_center_size(pos2(r.center().x, r.top() + 5.), g.size() + vec2(14., 2.));
            p.rect_filled(pill, 8., color);
            p.galley(pill.center() - g.size() / 2., g, INK);
        }
    }
    /// Small figures in one line, with card previews.
    pub(super) fn lineup(&mut self, ui: &Panel, cards: &[Card], at: Pos2, size: f32, id: egui::Id) {
        let r = vec2(size * 0.43, size * 0.54);
        for (slot, unit) in cards.iter().take(7).enumerate() {
            let c = at + vec2((slot as f32 + 0.5) * size, r.y + 1.);
            if !self.medal(ui, &unit.card_id, c, r, unit.golden) {
                let short = unit
                    .name
                    .split_whitespace()
                    .take(2)
                    .filter_map(|part| part.chars().next())
                    .collect::<String>();
                ui.painter().text(
                    c,
                    Align2::CENTER_CENTER,
                    short,
                    FontId::proportional(13.),
                    MUTED,
                );
            }
            let area = Rect::from_center_size(c, r * 2.);
            inspect(
                &ui.interact(area, id.with(slot), Sense::hover()),
                &unit.card_id,
            );
        }
    }
}
fn arch(r: Rect, hero: bool) -> egui::CornerRadius {
    let top = if hero { (r.width() * 0.42) as u8 } else { 9 };
    egui::CornerRadius {
        nw: top,
        ne: top,
        sw: 9,
        se: 9,
    }
}
/// Height of a printed card for each unit of width.
pub(super) const PRINTED: f32 = 1.426;
/// A gold coin with a number on it.
pub(super) fn coin(p: &egui::Painter, at: Pos2, r: f32, n: impl ToString) {
    p.circle_filled(at, r + 1.4, Color::from_rgb(62, 34, 12));
    p.circle_filled(at, r, Color::from_rgb(226, 160, 46));
    p.circle_stroke(
        at,
        r * 0.8,
        Stroke::new(1.0_f32, Color::from_rgb(255, 224, 138)),
    );
    carved(p, at, &n.to_string(), r * 1.35, Color::WHITE);
}
/// The table cards stand on: cloth in a wooden rim, lit from above.
pub(super) fn mat(p: &egui::Painter, r: Rect) {
    p.rect_filled(r.translate(vec2(0., 4.)), 13., Color::from_black_alpha(90));
    p.rect_filled(r, 12., WOOD[2]);
    // The rim catches light from above, and the light follows its corners.
    let rim = 7.;
    for (top, bottom, color) in [(0., 3., WOOD[0]), (2., 3., WOOD[1])] {
        let wood = Rect::from_min_max(r.min + vec2(0., top), r.max - vec2(0., bottom));
        p.rect_filled(wood, 12., color);
    }
    let field = r.shrink(rim);
    p.rect_filled(field, 7., CLOTH);
    let p = p.with_clip_rect(field.intersect(p.clip_rect()));
    let shade = Rect::from_min_max(
        pos2(field.left(), field.center().y),
        field.max - vec2(0., 5.),
    );
    fade(&p, shade, Color::TRANSPARENT, SHADE.gamma_multiply(0.75));
    glow(
        &p,
        pos2(field.center().x, field.top() + field.height() * 0.2),
        vec2(field.width() * 0.62, field.height() * 0.95),
        Color::from_rgba_unmultiplied(196, 112, 92, 58),
    );
    p.rect_stroke(
        field,
        7.,
        Stroke::new(1.4_f32, Color::from_rgb(150, 104, 58)),
        StrokeKind::Inside,
    );
}
/// What a round button on the table does.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sign {
    Upgrade,
    Refresh,
    Freeze,
    Power,
}
/// A round button in a metal ring, with its price on a coin.
pub(super) fn knob(
    p: &egui::Painter,
    at: Pos2,
    r: f32,
    sign: Sign,
    price: Option<i32>,
    [on, hot, hinted]: [bool; 3],
) {
    let base = match sign {
        Sign::Upgrade => Color::from_rgb(128, 58, 130),
        Sign::Refresh => Color::from_rgb(36, 112, 92),
        Sign::Freeze => Color::from_rgb(52, 108, 168),
        Sign::Power => Color::from_rgb(150, 82, 34),
    };
    let base = if on {
        mix(base, Color::WHITE, if hot { 0.16 } else { 0. })
    } else {
        mix(base, SHADE, 0.72)
    };
    let round = Vec2::splat(r);
    p.circle_filled(at + vec2(0., 3.), r + 1.5, Color::from_black_alpha(130));
    if hinted {
        for (more, alpha) in [(8., 0.18), (5., 0.36)] {
            p.circle_filled(at, r + more, AQUA.gamma_multiply(alpha));
        }
    }
    p.circle_filled(at, r, base);
    glow(
        p,
        at - vec2(0., r * 0.4),
        round * 0.9,
        Color::from_rgba_unmultiplied(255, 255, 255, if on { 46 } else { 14 }),
    );
    let metal = if on {
        GOLD
    } else {
        [Color::from_rgb(122, 108, 122), Color::from_rgb(58, 46, 64)]
    };
    band(p, at, round, (r * 0.15).clamp(2.6, 5.), metal);
    if hinted {
        p.circle_stroke(at, r + 2.4, Stroke::new(3.0_f32, AQUA));
    }
    let ink = if on { CREAM } else { MUTED.gamma_multiply(0.7) };
    let line = Stroke::new((r * 0.11).clamp(1.8, 3.4), ink);
    let k = r * 0.52;
    let to = |x: f32, y: f32| at + vec2(x, y) * k;
    match sign {
        Sign::Upgrade => {
            let head = vec![to(-0.82, -0.02), to(0., -0.95), to(0.82, -0.02)];
            p.add(Shape::convex_polygon(head, ink, Stroke::NONE));
            p.rect_filled(
                Rect::from_two_pos(to(-0.32, -0.08), to(0.32, 0.86)),
                1.,
                ink,
            );
        }
        Sign::Refresh => {
            for turn in [0., std::f32::consts::PI] {
                let arc = (0..=10)
                    .map(|i| {
                        let a = turn + 0.35 + 2.1 * i as f32 / 10.;
                        to(a.cos() * 0.82, a.sin() * 0.82)
                    })
                    .collect::<Vec<_>>();
                let a: f32 = turn + 0.35 + 2.1;
                let (tip, side) = (vec2(-a.sin(), a.cos()), vec2(a.cos(), a.sin()));
                let end = side * 0.82;
                let head = [
                    end + tip * 0.52,
                    end - tip * 0.06 + side * 0.36,
                    end - tip * 0.06 - side * 0.36,
                ]
                .map(|v| to(v.x, v.y))
                .to_vec();
                p.add(Shape::line(arc, line));
                p.add(Shape::convex_polygon(head, ink, Stroke::NONE));
            }
        }
        Sign::Freeze => {
            for i in 0..6 {
                let a = std::f32::consts::TAU * i as f32 / 6. + std::f32::consts::FRAC_PI_6;
                let d = vec2(a.cos(), a.sin());
                let n = vec2(-d.y, d.x);
                let tip = d * 0.98;
                p.line_segment([at, to(tip.x, tip.y)], line);
                for side in [-1., 1.] {
                    let (a, b) = (d * 0.52, d * 0.80 + n * 0.28 * side);
                    p.line_segment([to(a.x, a.y), to(b.x, b.y)], line);
                }
            }
        }
        Sign::Power => {
            for (x, y) in [(0., 1.), (1., 0.)] {
                let (a, b) = (vec2(x, y) * 1.05, vec2(y, x) * 0.26);
                let star = [a, b, -a, -b].map(|v| to(v.x, v.y)).to_vec();
                p.add(Shape::convex_polygon(star, ink, Stroke::NONE));
            }
        }
    }
    if let Some(n) = price {
        coin(p, at + vec2(r * 0.76, -r * 0.72), (r * 0.36).max(9.5), n);
    }
}
/// The burning rope. `left` runs from one down to zero.
pub(super) fn rope(p: &egui::Painter, r: Rect, left: f32, time: f64) {
    let y = r.center().y;
    let thick = 7.;
    let end = r.left() + r.width() * left.clamp(0., 1.);
    let ash = Rect::from_min_max(pos2(end, y - 1.5), pos2(r.right(), y + 1.5));
    p.rect_filled(ash, 1.5, Color::from_rgb(58, 42, 52));
    let line = Rect::from_min_max(pos2(r.left(), y - thick / 2.), pos2(end, y + thick / 2.));
    p.rect_filled(line, 3., Color::from_rgb(94, 58, 34));
    p.rect_filled(
        line.shrink2(vec2(0., 1.2)),
        2.5,
        Color::from_rgb(184, 128, 72),
    );
    let twist = Stroke::new(1.6_f32, Color::from_rgb(108, 68, 40));
    let clip = p.with_clip_rect(line.intersect(p.clip_rect()));
    let mut x = r.left() - 4.;
    while x < end {
        clip.line_segment(
            [pos2(x, y + thick / 2.), pos2(x + 6., y - thick / 2.)],
            twist,
        );
        x += 7.;
    }
    if left <= 0. {
        return;
    }
    let beat = 1. + 0.12 * (time * 17.).sin() as f32 + 0.08 * (time * 29.).sin() as f32;
    let at = pos2(end, y);
    for (size, color) in [
        (26., Color::from_rgba_unmultiplied(255, 120, 40, 120)),
        (13., Color::from_rgba_unmultiplied(255, 200, 90, 220)),
        (6., Color::from_rgb(255, 250, 220)),
    ] {
        glow(p, at, Vec2::splat(size * beat), color);
    }
}
/// The edge of the bar: one plank across the page with a lit top.
pub(super) fn counter(p: &egui::Painter, r: Rect) {
    fade(p, r, WOOD[1], WOOD[2]);
    let lip = Rect::from_min_size(r.min, vec2(r.width(), 5.));
    fade(p, lip, Color::from_rgb(196, 128, 74), WOOD[0]);
    fade(
        p,
        Rect::from_min_size(r.left_bottom(), vec2(r.width(), 14.)),
        Color::from_black_alpha(120),
        Color::TRANSPARENT,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_numbers_stay_short() {
        assert_eq!(short(9_999), "9999");
        assert_eq!(short(12_345), "12k");
    }
}
