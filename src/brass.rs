//! MechaBob himself, and the brass, wood and lamplight around him.
use super::*;
use egui::{
    Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
    epaint::Vertex, pos2,
};
pub(super) use mechabob::mood::Mood;
use mechabob::mood::{HEAD, SIZE};

const RIVET: Color = Color::from_rgb(58, 38, 30);
const LIP: Color = Color::from_rgb(84, 48, 20);

/// An embedded picture, read once and kept by the window.
pub(super) fn texture(
    ctx: &egui::Context,
    name: &'static str,
    data: &[u8],
    tiled: bool,
) -> TextureHandle {
    let key = egui::Id::new(("artwork", name));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return t;
    }
    let im = image::load_from_memory(data)
        .expect("embedded artwork")
        .into_rgba8();
    let size = [im.width() as usize, im.height() as usize];
    let options = TextureOptions {
        wrap_mode: if tiled {
            egui::TextureWrapMode::MirroredRepeat
        } else {
            egui::TextureWrapMode::ClampToEdge
        },
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &im);
    let t = ctx.load_texture(name, pixels, options);
    ctx.data_mut(|d| d.insert_temp(key, t.clone()));
    t
}
fn portrait(ctx: &egui::Context, mood: Mood) -> TextureHandle {
    let name = match mood {
        Mood::Ready => "ready",
        Mood::Think => "think",
        Mood::Glad => "glad",
        Mood::Sorry => "sorry",
        Mood::Asleep => "asleep",
    };
    texture(ctx, name, mood.picture(), false)
}
/// How wide MechaBob is for each unit of height.
pub(super) const BROAD: f32 = SIZE.0 as f32 / SIZE.1 as f32;
/// MechaBob from the chest up. `foot` is the middle of the edge he stands behind.
pub(super) fn bob(p: &egui::Painter, mood: Mood, foot: Pos2, high: f32) {
    let size = vec2(high * BROAD, high);
    let r = Rect::from_min_size(foot - vec2(size.x / 2., size.y), size);
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    p.image(portrait(p.ctx(), mood).id(), r, whole, Color::WHITE);
}
/// His face in a brass ring, beside the things he says.
pub(super) fn face(p: &egui::Painter, mood: Mood, c: Pos2, r: f32) {
    p.circle_filled(c + vec2(0., 1.5), r + 1.5, Color::from_black_alpha(110));
    p.circle_filled(c, r, Color::from_rgb(24, 36, 62));
    let round = Vec2::splat(r);
    glow(p, c, round, Color::from_rgba_unmultiplied(70, 110, 180, 90));
    let (w, h) = (SIZE.0 as f32, SIZE.1 as f32);
    let (left, top, side) = (HEAD.0 as f32, HEAD.1 as f32, HEAD.2 as f32);
    let mut m = Mesh::with_texture(portrait(p.ctx(), mood).id());
    const N: u32 = 48;
    for i in 0..=N {
        let a = std::f32::consts::TAU * i as f32 / N as f32;
        // The middle of the picture first, then its rim.
        let d = if i == N {
            Vec2::ZERO
        } else {
            vec2(a.cos(), a.sin())
        };
        m.vertices.push(Vertex {
            pos: c + d * r,
            uv: pos2(
                (left + side * (0.5 + d.x / 2.)) / w,
                (top + side * (0.5 + d.y / 2.)) / h,
            ),
            color: Color::WHITE,
        });
    }
    for i in 0..N {
        m.add_triangle(N, i, (i + 1) % N);
    }
    p.add(Shape::mesh(m));
    band(p, c, round, (r * 0.13).clamp(2., 5.), BRASS);
}
/// The same, as part of a row of text.
pub(super) fn head(ui: &mut Panel, mood: Mood, r: f32) -> egui::Response {
    let (area, res) = ui.allocate_exact_size(Vec2::splat(r * 2. + 4.), Sense::hover());
    face(ui.painter(), mood, area.center(), r);
    res
}
/// The name in gold letters with the glowing rune.
pub(super) fn wordmark(p: &egui::Painter, left: Pos2, width: f32) {
    let t = texture(
        p.ctx(),
        "wordmark",
        include_bytes!("../assets/wordmark.png"),
        false,
    );
    let size = vec2(width, width / t.aspect_ratio());
    let r = Rect::from_min_size(left - vec2(0., size.y / 2.), size);
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    p.image(t.id(), r, whole, Color::WHITE);
}
/// Dark boards that keep their size however large the table is.
pub(super) fn planks(p: &egui::Painter, r: Rect) {
    let data = include_bytes!("../assets/planks.jpg");
    let t = texture(p.ctx(), "planks", data, true);
    let size = vec2(1060., 1060. / t.aspect_ratio());
    let part = pos2(r.width() / size.x, r.height() / size.y);
    let uv = Rect::from_min_max(pos2(0., 0.), part);
    p.image(t.id(), r, uv, Color::WHITE);
}
/// A riveted brass frame. The corners keep their shape, the bars stretch.
pub(super) fn frame(p: &egui::Painter, r: Rect, corner: f32) {
    let data = include_bytes!("../assets/frame.png");
    let t = texture(p.ctx(), "frame", data, false);
    let n = t.size_vec2().x;
    let c = (n - 2.) / 2.;
    // The picture is cut in the middle of the two pixels between its corners.
    let at = [0., c / n, (c + 2.) / n, 1.];
    let xs = [r.left(), r.left() + corner, r.right() - corner, r.right()];
    let ys = [r.top(), r.top() + corner, r.bottom() - corner, r.bottom()];
    let mut m = Mesh::with_texture(t.id());
    for j in 0..3 {
        for i in 0..3 {
            if (i, j) == (1, 1) {
                continue;
            }
            m.add_rect_with_uv(
                Rect::from_min_max(pos2(xs[i], ys[j]), pos2(xs[i + 1], ys[j + 1])),
                Rect::from_min_max(pos2(at[i], at[j]), pos2(at[i + 1], at[j + 1])),
                Color::WHITE,
            );
        }
    }
    p.add(Shape::mesh(m));
}
/// A plate with round corners, lighter at the top than at the bottom.
fn slab(p: &egui::Painter, r: Rect, round: f32, top: Color, bottom: Color) {
    let tone = |y: f32| top.lerp_to_gamma(bottom, (y - r.top()) / r.height().max(1.));
    let mut m = Mesh::default();
    let mut add = |pos: Pos2| {
        m.vertices.push(Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color: tone(pos.y),
        });
    };
    add(r.center());
    let inner = r.shrink(round);
    let corners = [
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
        inner.right_top(),
    ];
    for (i, c) in corners.into_iter().enumerate() {
        for step in 0..=6 {
            let a = std::f32::consts::FRAC_PI_2 * (i as f32 + step as f32 / 6.);
            add(c + vec2(a.cos(), a.sin()) * round);
        }
    }
    let n = m.vertices.len() as u32 - 1;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(m));
}
pub(super) fn rivet(p: &egui::Painter, c: Pos2, r: f32) {
    p.circle_filled(c, r, RIVET);
    p.circle_filled(
        c - vec2(r, r) * 0.3,
        r * 0.42,
        Color::from_rgb(214, 172, 120),
    );
}
/// The face of a brass button. Text goes on top in `INK`.
pub(super) fn plate(p: &egui::Painter, r: Rect, hot: f32, down: bool) {
    let round = 7_f32.min(r.height() / 3.);
    p.rect_filled(
        r.translate(vec2(0., 2.5)),
        round,
        Color::from_black_alpha(120),
    );
    let light = |c: Color| c.lerp_to_gamma(Color::WHITE, 0.22 * hot);
    let (mut top, mut bottom) = (
        light(Color::from_rgb(255, 219, 124)),
        light(Color::from_rgb(214, 140, 46)),
    );
    if down {
        (top, bottom) = (bottom, HONEY);
    }
    slab(p, r, round, top, bottom);
    p.rect_stroke(r, round, Stroke::new(1.3_f32, LIP), StrokeKind::Inside);
    let shine = Rect::from_min_size(
        r.min + vec2(round, 1.8),
        vec2((r.width() - 2. * round).max(0.), 1.2),
    );
    p.rect_filled(
        shine,
        0.6,
        Color::from_rgba_unmultiplied(255, 246, 206, 170),
    );
    if r.width() > 112. {
        for x in [r.left() + 10., r.right() - 10.] {
            rivet(p, pos2(x, r.center().y), 2.3);
        }
    }
}
/// The one button on a page that matters most.
pub(super) struct Primary<'a> {
    label: &'a str,
    size: Vec2,
}
pub(super) fn primary(label: &str) -> Primary<'_> {
    Primary {
        label,
        size: vec2(130., 36.),
    }
}
impl Primary<'_> {
    pub(super) fn min_size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }
}
impl egui::Widget for Primary<'_> {
    fn ui(self, ui: &mut Panel) -> egui::Response {
        let text = ui
            .painter()
            .layout_no_wrap(self.label.into(), display(17.), INK);
        let size = self.size.max(text.size() + vec2(40., 10.));
        let (r, res) = ui.allocate_at_least(size, Sense::click());
        res.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), self.label)
        });
        let hot = ui.ctx().animate_bool(res.id, res.hovered());
        let down = res.is_pointer_button_down_on();
        let p = ui.painter();
        plate(p, r, hot, down);
        let press = vec2(0., if down { 1. } else { 0. });
        p.galley(r.center() - text.size() / 2. + press, text, INK);
        if res.has_focus() {
            let edge = Stroke::new(1.5_f32, CREAM);
            p.rect_stroke(r.expand(2.5), 9., edge, StrokeKind::Outside);
        }
        res.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}
/// A cog that turns while something is being worked out.
pub(super) fn cog(p: &egui::Painter, c: Pos2, r: f32, turn: f32, color: Color) {
    const TEETH: usize = 8;
    let mut m = Mesh::default();
    let mut add = |a: f32, k: f32| {
        m.vertices.push(Vertex {
            pos: c + vec2(a.cos(), a.sin()) * r * k,
            uv: egui::epaint::WHITE_UV,
            color,
        });
    };
    let mut n = 0;
    for tooth in 0..TEETH {
        for (part, out) in [(0., 0.76), (0.14, 1.), (0.46, 1.), (0.60, 0.76)] {
            let a = turn + std::f32::consts::TAU * (tooth as f32 + part) / TEETH as f32;
            add(a, out);
            add(a, 0.38);
            n += 1;
        }
    }
    for i in 0..n {
        let (a, b) = (2 * i, 2 * ((i + 1) % n));
        m.add_triangle(a, a + 1, b);
        m.add_triangle(a + 1, b, b + 1);
    }
    p.add(Shape::mesh(m));
}
pub(super) fn working(ui: &mut Panel, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let turn = ui.input(|i| i.time * 1.9) as f32 % std::f32::consts::TAU;
    cog(ui.painter(), r.center(), size / 2., turn, HONEY);
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}
