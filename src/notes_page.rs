//! Notes to yourself, and the small window that writes one from anywhere.
use super::*;
use egui::{Align, FontId, Key, Layout, Sense, pos2};
use mechabob::notes::{Book, LAST_TURN, LONGEST, Note};
use std::collections::BTreeSet;

/// Shown while there are no notes yet.
const IDEAS: [(&str, Option<(i32, i32)>); 3] = [
    ("Look at the next opponent before placing minions", None),
    (
        "Spend the last gold on purpose: refresh, freeze or upgrade",
        Some((5, 7)),
    ),
    (
        "Is this board still winning fights? If not, stop upgrading",
        Some((8, 9)),
    ),
];
struct Draft {
    note: Note,
    /// The note being changed, or nothing for a new one.
    at: Option<usize>,
    /// The text field takes the keyboard once.
    fresh: bool,
}
pub(super) struct Pad {
    book: Book,
    draft: Option<Draft>,
    /// The note deleted last, and where it was.
    gone: Option<(usize, Note)>,
}
impl Pad {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            book: Book::open(root),
            draft: None,
            gone: None,
        }
    }
    /// Opens the editor on top of the current page.
    pub(super) fn write(&mut self, mut note: Note) {
        note.tidy();
        self.draft = Some(Draft {
            note,
            at: None,
            fresh: true,
        });
    }
    pub(super) fn open(&self) -> bool {
        self.draft.is_some()
    }
}
/// A list of names that can be searched. The first entry clears the value.
fn names(ui: &mut Panel, id: &str, any: &str, value: &mut String, all: &BTreeSet<&str>) {
    let key = ui.id().with((id, "filter"));
    let shown = if value.is_empty() {
        any
    } else {
        value.as_str()
    };
    let width = ui.available_width();
    let shown = fit(ui, shown, FontId::proportional(15.), width - 40.);
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .height(300.)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(Text::new(shown).color(if value.is_empty() { MUTED } else { CREAM }))
        .show_ui(ui, |ui| {
            let mut filter = ui
                .data_mut(|d| d.get_temp::<String>(key))
                .unwrap_or_default();
            let field = ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .hint_text("Search")
                    .desired_width(180.),
            );
            field.request_focus();
            let q = filter.to_lowercase();
            let mut picked = None;
            if ui.selectable_label(value.is_empty(), any).clicked() {
                picked = Some(String::new());
            }
            let found = all.iter().filter(|n| n.to_lowercase().contains(&q));
            for name in found.take(60) {
                if ui.selectable_label(value == name, *name).clicked() {
                    picked = Some((*name).to_owned());
                }
            }
            if let Some(picked) = picked {
                *value = picked;
                filter.clear();
                ui.memory_mut(|m| m.close_popup());
            }
            ui.data_mut(|d| d.insert_temp(key, filter));
        });
}
fn field(ui: &mut Panel, label: &str, add: impl FnOnce(&mut Panel)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.;
        ui.label(Text::new(label).size(13.5).color(MUTED));
        add(ui);
    });
}
/// Every turn in a row. Select one, or drag over a few.
fn turns(ui: &mut Panel, value: &mut Option<(i32, i32)>) {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click_and_drag());
    let w = r.width() / LAST_TURN as f32;
    let under = |p: egui::Pos2| (((p.x - r.left()) / w) as i32 + 1).clamp(1, LAST_TURN);
    if let Some(turn) = res.interact_pointer_pos().map(under) {
        let from = ui.input(|i| i.pointer.press_origin()).map_or(turn, under);
        if res.clicked() {
            let same = *value == Some((turn, turn));
            *value = (!same).then_some((turn, turn));
        } else if res.dragged() {
            *value = Some((from.min(turn), from.max(turn)));
        }
    }
    let over = res.hover_pos().map(under);
    let p = ui.painter();
    for turn in 1..=LAST_TURN {
        let left = r.left() + (turn - 1) as f32 * w;
        let at = egui::Rect::from_min_size(egui::pos2(left, r.top()), vec2(w - 3., r.height()));
        let on = value.is_some_and(|(a, b)| (a..=b).contains(&turn));
        let (fill, ink) = match (on, over == Some(turn)) {
            (true, _) => (HONEY, INK),
            (_, true) => (Color::from_rgb(56, 73, 102), CREAM),
            _ => (LIFT, MUTED),
        };
        p.rect_filled(at, 6., fill);
        p.text(
            at.center(),
            egui::Align2::CENTER_CENTER,
            turn,
            display(14.),
            ink,
        );
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand);
}
impl Desk {
    fn keep_notes(&mut self) {
        if let Err(e) = self.pad.book.save() {
            self.status = format!("Could not save your notes · {e}");
        }
    }
    /// The editor. It stays on top of whatever page asked for it.
    pub(super) fn note_window(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.pad.draft else {
            return;
        };
        let cat = self.cat.clone();
        let heroes = cat
            .cards
            .values()
            .filter(|d| d.is_hero && d.card_type == "HERO")
            .map(|d| d.name.as_str())
            .collect::<BTreeSet<_>>();
        let builds = cat.builds.iter().map(|b| b.name.as_str()).collect();
        let cards = cat
            .cards
            .values()
            .filter(|d| (d.is_pool_minion || d.is_pool_spell) && d.normal_db.is_none())
            .map(|d| d.name.as_str())
            .collect();
        let (mut save, mut drop, mut cancel) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::new("note"))
            .frame(shell::window_frame())
            .show(ctx, |ui| {
                ui.set_width(470_f32.min(ui.ctx().screen_rect().width() - 60.));
                heading(
                    ui,
                    if draft.at.is_some() {
                        "Change this note"
                    } else {
                        "Remember this"
                    },
                );
                ui.add_space(4.);
                let text = ui.add(
                    egui::TextEdit::multiline(&mut draft.note.text)
                        .hint_text("What do you want to be told?")
                        .font(FontId::proportional(19.))
                        .char_limit(LONGEST)
                        .margin(egui::Margin::symmetric(12, 10))
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut draft.fresh) {
                    text.request_focus();
                }
                // Notes are one line, so Enter means done.
                if text.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    save = true;
                }
                ui.add_space(8.);
                field(ui, "Turn · drag for more than one", |ui| {
                    turns(ui, &mut draft.note.turns);
                });
                ui.add_space(8.);
                ui.columns(3, |cols| {
                    let n = &mut draft.note;
                    field(&mut cols[0], "Hero", |ui| {
                        names(ui, "note hero", "Any hero", &mut n.hero, &heroes);
                    });
                    field(&mut cols[1], "Build", |ui| {
                        names(ui, "note build", "Any build", &mut n.build, &builds);
                    });
                    field(&mut cols[2], "Card on offer", |ui| {
                        names(ui, "note card", "Any card", &mut n.card, &cards);
                    });
                });
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(4., 18.), Sense::hover());
                    ui.painter().rect_filled(r, 2., HONEY);
                    ui.label(
                        Text::new(format!("Shows {}.", draft.note.moment()))
                            .size(15.5)
                            .color(CREAM),
                    );
                });
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    let ready = !draft.note.text.trim().is_empty();
                    save |= ui.add_enabled(ready, primary("Save")).clicked();
                    save &= ready;
                    cancel = ui.button("Cancel").clicked();
                    if draft.at.is_some() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            drop = ui.button("Delete").clicked();
                        });
                    }
                });
            });
        cancel |= modal.should_close();
        if !(save || drop || cancel) {
            return;
        }
        let Some(mut draft) = self.pad.draft.take() else {
            return;
        };
        let notes = &mut self.pad.book.notes;
        if drop && let Some(i) = draft.at.filter(|i| *i < notes.len()) {
            self.pad.gone = Some((i, notes.remove(i)));
        } else if save {
            draft.note.tidy();
            let moment = draft.note.moment();
            match draft.at.and_then(|i| notes.get_mut(i)) {
                Some(old) => *old = draft.note,
                None => notes.insert(0, draft.note),
            }
            self.status = format!("Saved. You will see it {moment}.");
        } else {
            return;
        }
        self.keep_notes();
    }
    pub(super) fn notes_page(&mut self, ui: &mut Panel) {
        self.pad.book.refresh();
        bar_wrapped(ui, |ui| {
            if ui.add(primary("New note")).clicked() {
                self.pad.write(Note::default());
            }
            ui.label(
                Text::new(
                    "MechaBob shows a note in the game when its moment comes, once, in your words.",
                )
                .color(MUTED),
            );
        });
        ui.add_space(4.);
        if let Some((at, note)) = self.pad.gone.clone() {
            bar_wrapped(ui, |ui| {
                ui.label(format!("Deleted “{}”", note.text));
                if ui.button("Undo").clicked() {
                    let notes = &mut self.pad.book.notes;
                    notes.insert(at.min(notes.len()), note);
                    self.pad.gone = None;
                    self.keep_notes();
                }
            });
        }
        let mut changed = false;
        let mut edit = None;
        for (i, note) in self.pad.book.notes.iter_mut().enumerate() {
            let width = ui.available_width().min(820.);
            let pen = if note.off {
                PEN.gamma_multiply(0.6)
            } else {
                PEN
            };
            let p = ui.painter();
            let text = p.layout(note.text.clone(), display(18.5), pen, width - 110.);
            let when = format!("Shows {}", note.moment());
            let when = p.layout(when, FontId::proportional(14.5), pen, width - 110.);
            let height = text.size().y + when.size().y + 26.;
            let (r, res) = ui.allocate_exact_size(vec2(width, height), Sense::click());
            let p = ui.painter();
            let sheet = if note.off {
                PAPER.lerp_to_gamma(INK, 0.45)
            } else if res.hovered() {
                PAPER.lerp_to_gamma(Color::WHITE, 0.4)
            } else {
                PAPER
            };
            p.rect_filled(r.translate(vec2(0., 3.)), 4., Color::from_black_alpha(110));
            p.rect_filled(r, 4., sheet);
            let below = text.size().y + 1.;
            p.galley(r.min + vec2(20., 11.), text, pen);
            p.galley(r.min + vec2(20., 11. + below), when, pen);
            // The switch sits on the row and takes its own clicks.
            let track =
                egui::Rect::from_center_size(pos2(r.right() - 32., r.center().y), vec2(36., 20.));
            let switch = ui
                .interact(track.expand(8.), res.id.with("on"), Sense::click())
                .on_hover_text(if note.off { "Off" } else { "On" })
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if switch.clicked() {
                note.off = !note.off;
                changed = true;
            }
            let how = ui.ctx().animate_bool(switch.id, !note.off);
            let p = ui.painter();
            let back = Color::from_rgb(156, 126, 96).lerp_to_gamma(PEN, how);
            p.rect_filled(track, 10., back);
            p.circle_filled(
                pos2(track.left() + 10. + 16. * how, track.center().y),
                7.,
                PAPER,
            );
            if res
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Change or delete")
                .clicked()
            {
                edit = Some(i);
            }
            ui.add_space(5.);
        }
        if let Some(i) = edit {
            self.pad.draft = Some(Draft {
                note: self.pad.book.notes[i].clone(),
                at: Some(i),
                fresh: true,
            });
        }
        if changed {
            self.keep_notes();
        }
        self.suggestions(ui);
    }
    /// Notes worth having, from the last game or as a first example.
    fn suggestions(&mut self, ui: &mut Panel) {
        let known = |text: &str| self.pad.book.notes.iter().any(|n| n.text == text);
        let mut all = vec![];
        if let Some(lesson) = mechabob::insights::lesson(&self.records)
            && !known(&lesson.title)
        {
            let mut note = Note::new(&lesson.title);
            // A turn early, while there is still something to do about it.
            let turn = lesson
                .step
                .and_then(|i| self.records[0].1.steps.get(i))
                .map(|s| (s.state.turn - 1).max(1));
            note.turns = turn.map(|t| (t, t));
            all.push(("From your last game", note));
        }
        if self.pad.book.notes.is_empty() {
            for (text, turns) in IDEAS {
                let mut note = Note::new(text);
                note.turns = turns;
                all.push(("An example", note));
            }
        }
        if all.is_empty() {
            return;
        }
        ui.add_space(10.);
        heading(ui, "Ideas");
        let mut add = None;
        let gap = 14.;
        let cols = ((ui.available_width() + gap) / 300.).floor().clamp(1., 4.);
        let w = (ui.available_width() - gap * (cols - 1.)) / cols;
        for (line, sheets) in all.chunks(cols as usize).enumerate() {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 156.), Sense::hover());
            for (i, (from, note)) in sheets.iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    row.min + vec2(i as f32 * (w + gap), 0.),
                    vec2(w, row.height() - 8.),
                );
                let res = ui
                    .interact(r, ui.id().with(("idea", line, i)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let hot = res.hovered();
                let r = r.translate(vec2(0., if hot { -2. } else { 0. }));
                let p = ui.painter();
                p.rect_filled(r.translate(vec2(0., 4.)), 4., Color::from_black_alpha(110));
                let sheet = PAPER.lerp_to_gamma(INK, if hot { 0. } else { 0.14 });
                p.rect_filled(r, 4., sheet);
                let text = p.layout(note.text.clone(), display(18.), PEN, w - 36.);
                p.galley(r.min + vec2(18., 14.), text, PEN);
                let about = format!("{from}. Shows {}.", note.moment());
                let about = p.layout(about, FontId::proportional(13.5), PEN, w - 100.);
                let at = pos2(r.left() + 18., r.bottom() - 14. - about.size().y);
                p.galley(at, about, PEN);
                // A plus in ink, like something written in the margin.
                let c = r.max - vec2(30., 28.);
                p.circle_filled(c, 14., PEN);
                for d in [vec2(5.5, 0.), vec2(0., 5.5)] {
                    p.line_segment([c - d, c + d], egui::Stroke::new(2.2_f32, PAPER));
                }
                if res.on_hover_text("Add this note").clicked() {
                    add = Some(note.clone());
                }
            }
        }
        if let Some(note) = add {
            self.pad.write(note);
        }
    }
    /// Starts a note about one recorded decision.
    pub(super) fn note_from(&mut self, game: usize, step: usize) {
        let s = &self.records[game].1.steps[step].state;
        let turn = s.turn.clamp(1, LAST_TURN);
        self.pad.write(Note {
            hero: s.hero.clone().unwrap_or_default(),
            turns: Some((turn, turn)),
            ..Default::default()
        });
    }
}
