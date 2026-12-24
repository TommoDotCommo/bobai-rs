//! Overlay settings. Every change applies to the running overlay at once.
use super::*;
use egui::{Align2, Rect, Sense, Stroke, StrokeKind, pos2};

/// Card rows that can be aligned, by overlay zone.
const ROWS: [(usize, &str); 5] = [
    (0, "Shop"),
    (1, "Board"),
    (3, "Offers"),
    (4, "Heroes"),
    (mechabob::view::WARP_ZONE, "Timewarp"),
];
const SCREENS: [&str; 4] = ["Tavern", "Offers", "Hero pick", "Timewarp"];

/// A setting with its name and description.
type Switch<'a> = (&'a mut bool, &'a str, &'a str);

impl Desk {
    pub(super) fn layout(&mut self, ui: &mut Panel) {
        let wide = ui.available_width() > 820.;
        let hide_solo = self.hide_solo();
        let mut rehearse = false;
        bar_wrapped(ui, |ui| {
            ui.label(Text::new("Changes apply right away, also while you play.").color(MUTED));
            rehearse = ui
                .button("Try it in a rehearsal")
                .on_hover_text("Plays your last game again with the overlay on top")
                .clicked();
        });
        if rehearse {
            self.rehearse_last();
        }
        ui.add_space(2.);
        box_ui(ui, |ui| {
            ui.columns(if wide { 3 } else { 1 }, |cols| {
                let last = cols.len() - 1;
                let s = &mut self.settings;
                slider(&mut cols[0], "Panel size", &mut s.size, 80..=150);
                slider(&mut cols[1.min(last)], "Opacity", &mut s.opacity, 40..=100);
                let ui = &mut cols[2.min(last)];
                ui.label(Text::new("Advisor").size(16.).color(CREAM));
                ui.horizontal(|ui| {
                    for (on, name, tip) in [
                        (true, "Focus", "The next plays and one priority tip"),
                        (false, "Details", "Every note, with numbers on cards"),
                    ] {
                        ui.selectable_value(&mut s.focus, on, name)
                            .on_hover_text(tip);
                    }
                });
            });
        });
        self.assist(ui);
        self.canvas(ui);
        let mut hide = hide_solo;
        let s = &mut self.settings;
        let groups: [(&str, Vec<Switch>); 4] = [
            (
                "On the table",
                vec![
                    (
                        &mut s.guides,
                        "Moves on the table",
                        "Rings, arrows and numbers on the cards themselves",
                    ),
                    (
                        &mut s.ask,
                        "Point at a card to ask",
                        "Rest the pointer on a card and MechaBob says what it thinks of it",
                    ),
                    (
                        &mut s.last_call,
                        "Last call",
                        "Name what is left to do before the shop closes",
                    ),
                    (
                        &mut s.flash,
                        "Flash rare cards",
                        "Triples and key cards light up as a new shop opens",
                    ),
                    (
                        &mut s.sound,
                        "Sound for rare cards",
                        "A soft chime with every flash",
                    ),
                    (
                        &mut s.motion,
                        "Movement",
                        "Fades and slow pulses. Off keeps everything still",
                    ),
                ],
            ),
            (
                "Panels",
                vec![
                    (
                        &mut s.enabled,
                        "Tracker",
                        "Scouted boards, the lobby and past fights",
                    ),
                    (
                        &mut s.counters,
                        "Turn and resources",
                        "Turn, tier, health and gold in the advisor",
                    ),
                    (
                        &mut s.pace,
                        "Average board",
                        "Your board's stats beside the average for the turn",
                    ),
                    (
                        &mut s.second,
                        "Second opinion",
                        "Plays ahead and names a stronger move. Duos only",
                    ),
                    (
                        &mut s.compact,
                        "Compact advisor",
                        "Only the next move, without notes below it",
                    ),
                    (
                        &mut s.keep_visible,
                        "Stay visible",
                        "Keep the overlay up while another window is active",
                    ),
                    (&mut s.images, "Card artwork", "Pictures in the panels"),
                    (
                        &mut s.previews,
                        "Card previews",
                        "Show the full card when you point at its name",
                    ),
                ],
            ),
            (
                "Card markers",
                vec![
                    (
                        &mut s.show,
                        "Card badges",
                        "Markers on the shop, your board and offers",
                    ),
                    (
                        &mut s.key_alerts,
                        "Key cards before pinning",
                        "Mark cards for likely builds before you pin one",
                    ),
                    (
                        &mut s.extras,
                        "Pairs and passes",
                        "Mark pairs, triples and cards your partner needs",
                    ),
                    (
                        &mut s.threats,
                        "Enemy threats",
                        "Point out dangerous minions in combat",
                    ),
                    (
                        &mut s.picks,
                        "Choice ranks",
                        "Rank heroes and offered cards",
                    ),
                ],
            ),
            (
                "Extra detail",
                vec![
                    (
                        &mut s.metrics,
                        "Fit and win changes",
                        "Numbers on markers in Details view",
                    ),
                    (
                        &mut s.outlook,
                        "Now and later",
                        "Current and future strength in Details view",
                    ),
                    (
                        &mut s.grades,
                        "Solo shop grades",
                        "How each card finished in past Solo games",
                    ),
                    (
                        &mut s.hotkeys,
                        "Hotkeys in Hearthstone",
                        "Ctrl Shift with A, B, F, W, Left or Right. Press F1 for the list",
                    ),
                    (
                        &mut hide,
                        "Hide Solo-only sections",
                        "For Duos players. Solo games still show everything",
                    ),
                ],
            ),
        ];
        ui.columns(if wide { 3 } else { 1 }, |cols| {
            let n = cols.len();
            for (i, (title, flags)) in groups.into_iter().enumerate() {
                // The last group goes under the shortest one.
                box_ui(&mut cols[i.min(n - 1)], |ui| {
                    heading(ui, title);
                    for (flag, name, detail) in flags {
                        if !hide_solo || name != "Solo shop grades" {
                            toggle(ui, flag, name, detail);
                        }
                    }
                });
            }
        });
        if hide != hide_solo {
            self.settings.hide_solo = Some(hide);
        }
        let s = &mut self.settings;
        section(ui, "Exact card row positions", |ui| {
            ui.small("Horizontal and vertical position and the gap between cards, in thousandths of the game window.");
            for &(i, label) in &ROWS {
                bar(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(80., 36.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(80.);
                            ui.label(label);
                        },
                    );
                    for (j, k) in ["Across", "Down", "Gap"].iter().enumerate() {
                        ui.add(
                            egui::DragValue::new(&mut s.row_mut(i)[j])
                                .range(40..=960)
                                .prefix(format!("{k}  ")),
                        );
                    }
                });
            }
        });
    }
    /// When help appears. The one choice that changes how a game feels.
    fn assist(&mut self, ui: &mut Panel) {
        use mechabob::moment::Assist;
        let now = &mut self.settings.assist;
        box_ui(ui, |ui| {
            bar_wrapped(ui, |ui| {
                heading(ui, "When MechaBob speaks up");
                ui.add_space(6.);
                key(ui, "Ctrl Shift A");
                ui.small("changes it during a game");
            });
            ui.add_space(2.);
            ui.columns(Assist::ALL.len(), |cols| {
                for (ui, level) in cols.iter_mut().zip(Assist::ALL) {
                    if choice(ui, *now == level, level.title(), level.detail()) {
                        *now = level;
                    }
                }
            });
        });
    }
    /// A scaled copy of the game window with panels and card rows to drag.
    fn canvas(&mut self, ui: &mut Panel) {
        let game = unsafe { FindWindowW(null(), wide("Hearthstone").as_ptr()) };
        let bounds = unsafe { bounds(game) };
        let (w, h) = (
            (bounds.right - bounds.left).max(1) as f32,
            (bounds.bottom - bounds.top).max(1) as f32,
        );
        box_ui(ui, |ui| {
            bar_wrapped(ui, |ui| {
                heading(ui, "Positions");
                ui.add_space(8.);
                for (i, name) in SCREENS.iter().enumerate() {
                    ui.selectable_value(&mut self.layout_zone, i, *name);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Reset positions")
                        .on_hover_text("Moves the panels and card rows back. Other settings stay.")
                        .clicked()
                    {
                        let fresh = Settings::default();
                        let s = &mut self.settings;
                        (s.advisor, s.tracker) = (fresh.advisor, fresh.tracker);
                        (s.rows, s.warp) = (fresh.rows, fresh.warp);
                    }
                });
            });
            ui.label(
                Text::new("Drag the panels, or a row of cards to line it up with the game.")
                    .size(14.5)
                    .color(MUTED),
            );
            let width = (ui.available_width() - 20.).min(330. * w / h);
            let screen = vec2(width, width * h / w);
            // The frame lies around the picture of the screen, never on it.
            let bar = 9.;
            let (area, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), screen.y + 2. * bar + 6.),
                Sense::hover(),
            );
            let r = Rect::from_center_size(area.center(), screen);
            mat(ui.painter(), r.expand(bar));
            let scale = r.width() / w;
            let p = ui.painter().with_clip_rect(r);
            // Cards from the last game stand in for the ones to come.
            let sample = |shop: bool| -> Vec<Card> {
                let steps = self.records.first().map(|(_, t)| &t.steps);
                let cards = |s: &State| {
                    if shop {
                        s.shop.clone()
                    } else {
                        s.board.clone()
                    }
                };
                steps
                    .into_iter()
                    .flatten()
                    .rev()
                    .map(|s| cards(&s.state))
                    .find(|c| c.iter().filter(|c| c.minion()).count() >= 5)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(Card::minion)
                    .collect()
            };
            let samples = [sample(true), sample(false)];
            let zone = self.layout_zone;
            let s = &mut self.settings;
            for &(i, label) in &ROWS {
                if (i < 3 && zone != 0) || (i >= 3 && i != zone + 2) {
                    continue;
                }
                let row = s.row_mut(i);
                let center = r.min
                    + vec2(
                        row[0] as f32 * r.width() / 1000.,
                        row[1] as f32 * r.height() / 1000.,
                    );
                // The gap is stored against the window height, like the overlay's.
                let gap = row[2] as f32 * r.height() / 1000.;
                let n = if i == 4 { 4 } else { 5 };
                let card = vec2((gap * 0.86).max(12.), (gap * 1.1).max(18.));
                let rect =
                    Rect::from_center_size(center, vec2(gap * (n - 1) as f32 + card.x, card.y));
                let res = ui
                    .interact(rect, ui.id().with(("row", i)), Sense::drag())
                    .on_hover_cursor(egui::CursorIcon::Grab);
                if res.dragged() {
                    let move_by = res.drag_delta();
                    let at = center + move_by;
                    row[0] = ((at.x - r.left()) / r.width() * 1000.)
                        .round()
                        .clamp(40., 960.) as i32;
                    row[1] = ((at.y - r.top()) / r.height() * 1000.)
                        .round()
                        .clamp(40., 960.) as i32;
                }
                let live = res.hovered() || res.dragged();
                if live {
                    p.rect_filled(rect.expand(5.), 8., HONEY.gamma_multiply(0.16));
                    p.rect_stroke(
                        rect.expand(5.),
                        8.,
                        Stroke::new(1.5_f32, HONEY),
                        StrokeKind::Inside,
                    );
                }
                for j in 0..n {
                    let x = center.x + gap * (j as f32 - (n - 1) as f32 / 2.);
                    let c = pos2(x, center.y);
                    let unit = samples.get(i).and_then(|cards| cards.get(j));
                    if i < 2 {
                        let r = vec2(card.x * 0.44, card.y * 0.46);
                        let id = unit.map_or("", |u| u.card_id.as_str());
                        let golden = unit.is_some_and(|u| u.golden);
                        self.art.medal(ui, id, c, r, golden);
                    } else {
                        let slot = Rect::from_center_size(c, card);
                        let look = Look::default();
                        self.art.frame(ui, "", slot, i == 4, look);
                    }
                }
                p.text(
                    pos2(center.x, rect.top() - 11.),
                    Align2::CENTER_CENTER,
                    label,
                    display(13.5),
                    CREAM,
                );
            }
            // Place the panels the way the overlay will after a size change.
            let next = unit_for(bounds.bottom - bounds.top, s.size);
            let mut shown = s.clone();
            shown.place(&bounds, next);
            let mut moved = false;
            for (label, pos, wide) in [
                ("Tracker", &mut shown.tracker, super::TRACKER_WIDTH),
                ("Advisor", &mut shown.advisor, super::ADVISOR_WIDTH),
            ] {
                let px = |v: i32| (v * next / 100) as f32;
                let size = vec2(px(wide), px(300)) * scale;
                let at = r.min
                    + vec2(
                        (pos[0] - bounds.left) as f32 * scale,
                        (pos[1] - bounds.top) as f32 * scale,
                    );
                let rect = Rect::from_min_size(at, size);
                let res = ui
                    .interact(rect, ui.id().with(label), Sense::drag())
                    .on_hover_cursor(egui::CursorIcon::Grab);
                if res.dragged() {
                    let to = (at - r.min + res.drag_delta())
                        .max(vec2(0., 0.))
                        .min((r.size() - size).max(vec2(0., 0.)));
                    *pos = [
                        bounds.left + (to.x / scale).round() as i32,
                        bounds.top + (to.y / scale).round() as i32,
                    ];
                    moved = true;
                }
                let live = res.hovered() || res.dragged();
                p.rect_filled(rect, 5., SIDE.gamma_multiply(s.opacity as f32 / 100.));
                p.rect_stroke(
                    rect,
                    5.,
                    if live {
                        Stroke::new(2_f32, HONEY)
                    } else {
                        Stroke::new(1_f32, COPPER)
                    },
                    StrokeKind::Inside,
                );
                p.text(
                    rect.left_top() + vec2(9., 14.),
                    Align2::LEFT_CENTER,
                    label,
                    display(13.5),
                    CREAM,
                );
                // The advisor's move and the tracker's rows, too small to read.
                let line = |x: f32, y: f32, part: f32, color: Color| {
                    let at = rect.left_top() + vec2(x, y);
                    let size = vec2((rect.width() - x - 9.) * part, 3.5);
                    let color = color.gamma_multiply(0.75);
                    p.rect_filled(Rect::from_min_size(at, size), 2., color);
                };
                let cards: Vec<_> = samples.iter().flatten().collect();
                let face = |n: usize| cards.get(n).map_or("", |c| c.card_id.as_str());
                if label == "Advisor" {
                    let at = rect.left_top() + vec2(20., 41.);
                    self.art.medal(ui, face(0), at, vec2(10., 12.2), false);
                    line(38., 33., 0.45, SPARK);
                    line(38., 42., 0.9, MUTED);
                    line(9., 62., 0.7, MUTED);
                    line(9., 71., 0.85, MUTED);
                } else {
                    for n in 0..3 {
                        let y = 34. + n as f32 * 17.;
                        let at = rect.left_top() + vec2(16., y);
                        self.art.medal(ui, face(n + 1), at, vec2(6., 7.3), false);
                        line(29., y - 2., [0.8, 0.6, 0.7][n], MUTED);
                    }
                }
            }
            if moved {
                s.tracker = shown.tracker;
                s.advisor = shown.advisor;
                s.unit = shown.unit;
                // The new places belong to this window, not to the last game's.
                s.game = shown.game;
            }
        });
    }
}
fn slider(ui: &mut Panel, name: &str, value: &mut i32, range: std::ops::RangeInclusive<i32>) {
    ui.horizontal(|ui| {
        ui.label(Text::new(name).size(16.).color(CREAM));
        ui.label(Text::new(format!("{value}%")).size(16.).color(MUTED));
    });
    ui.spacing_mut().slider_width = (ui.available_width() - 24.).min(270.);
    // A saved value between two steps stays until someone moves the slider.
    let mut next = *value;
    if ui
        .add(
            egui::Slider::new(&mut next, range)
                .step_by(5.)
                .show_value(false)
                .trailing_fill(true),
        )
        .changed()
    {
        *value = next;
    }
    ui.add_space(6.);
}
