//! Replay uses only the observations actually present for this turn.
use super::*;
use mechabob::coach::Attachment;
use std::collections::BTreeMap;

struct Page<'a> {
    key: String,
    label: String,
    left: String,
    right: String,
    friendly: &'a [Card],
    other: &'a [Card],
}

impl<'a> Page<'a> {
    fn fight(key: String, label: String, w: &'a Wave) -> Self {
        let role = if w.ours { "YOU" } else { "PARTNER" };
        Self {
            key,
            label,
            left: format!("{role}   /   {}", w.left.hero),
            right: format!("OPPONENT   /   {}", w.right.hero),
            friendly: &w.left.board,
            other: &w.right.board,
        }
    }
}

pub(super) fn show(
    ui: &mut Panel,
    art: &mut Art,
    cat: &Catalog,
    tape: &Tape,
    game: usize,
    turn: i32,
) {
    let Some(r) = tape.stages.get(&turn) else {
        return;
    };
    let mut pages = vec![];
    if let Some(s) = &r.recruit {
        pages.push(Page {
            key: "recruit".into(),
            label: "Recruit end".into(),
            left: "Your board".into(),
            right: "Hand".into(),
            friendly: &s.board,
            other: &s.hand,
        });
    }
    if let Some(w) = &r.opening {
        pages.push(Page::fight("opening".into(), "Opening".into(), w));
    }
    for (i, w) in tape
        .waves
        .iter()
        .filter(|w| w.left.turn == turn)
        .enumerate()
    {
        let n = i + 1;
        pages.push(Page::fight(
            format!("wave{n}"),
            if i == 0 {
                "First attack".into()
            } else {
                format!("Wave {n}")
            },
            w,
        ));
    }
    if let Some(w) = &r.finish {
        pages.push(Page::fight("finish".into(), "Final hit".into(), w));
    }
    if pages.is_empty() {
        return;
    }
    let id = ui.id().with(("combat stages", game, turn));
    let mut selected = ui
        .data(|d| d.get_temp::<usize>(id))
        .filter(|&i| i < pages.len());
    box_ui(ui, |ui| {
        bar_wrapped(ui, |ui| {
            heading(ui, "Combat");
            if let Some(outcome) = tape.fights.get(&turn) {
                styled(
                    ui,
                    outcome,
                    16.,
                    match outcome.as_str() {
                        "Loss" => ROSE,
                        "Win" => AQUA,
                        _ => MUTED,
                    },
                );
            }
            if let Some(n) = r.damage_taken.filter(|n| *n > 0) {
                styled(ui, format!("{n} damage taken"), 15., ROSE);
            }
            for (i, p) in pages.iter().enumerate() {
                if ui.selectable_label(selected == Some(i), &p.label).clicked() {
                    selected = if selected == Some(i) { None } else { Some(i) };
                }
            }
        });
        let Some(page) = selected.map(|i| &pages[i]) else {
            return;
        };
        ui.separator();
        if matches!(page.key.as_str(), "opening" | "wave1")
            && let Some(first) = tape.waves.iter().find(|w| w.left.turn == turn)
        {
            let changes = r.opening_changes(first);
            if !changes.is_empty() {
                ui.collapsing(
                    format!("Changes before the first attack   ·   {}", changes.len()),
                    |ui| {
                        for line in changes {
                            rich(ui, line);
                        }
                    },
                );
            }
        }
        for (name, cards) in [(&page.left, page.friendly), (&page.right, page.other)] {
            if cards.is_empty() {
                styled(ui, format!("{name}   ·   Empty"), 15., MUTED);
            } else {
                art.cards(ui, name, cards);
            }
        }
        if let Some(effects) = r.effects.get(&page.key).filter(|v| !v.is_empty()) {
            ui.push_id(&page.key, |ui| {
                ui.collapsing(
                    format!("Attached enchantments   ·   {}", effects.len()),
                    |ui| {
                        for (role, cards) in
                            [(&page.left, page.friendly), (&page.right, page.other)]
                        {
                            for c in cards {
                                modifiers(ui, cat, role, c, effects);
                            }
                        }
                    },
                );
            });
        }
    });
    ui.data_mut(|d| {
        if let Some(i) = selected {
            d.insert_temp(id, i)
        } else {
            d.remove::<usize>(id)
        }
    });
}

fn modifiers(ui: &mut Panel, cat: &Catalog, role: &str, c: &Card, effects: &[Attachment]) {
    let mut grouped = BTreeMap::new();
    for e in effects.iter().filter(|e| e.host == c.entity_id) {
        *grouped.entry((&e.card, e.values)).or_insert(0usize) += 1;
    }
    if grouped.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        styled(
            ui,
            format!(
                "{} {} · {}",
                role.split_whitespace().next().unwrap_or_default(),
                c.zone_position,
                c.name
            ),
            16.,
            CREAM,
        );
        for ((id, values), n) in grouped {
            let name = cat
                .cards
                .get(id)
                .map(|d| &d.name)
                .filter(|v| !v.is_empty())
                .unwrap_or(id);
            let label = if n == 1 {
                name.clone()
            } else {
                format!("{name} ×{n}")
            };
            let mut detail = id.clone();
            for (i, value) in values.iter().enumerate() {
                if let Some(value) = value {
                    detail += &format!("\nScript value {} · {value}", i + 1);
                }
            }
            ui.label(Text::new(label).color(SILVER).size(15.))
                .on_hover_text(detail);
        }
    });
}

use mechabob::{
    combat,
    combat_lab::{self, OUTCOMES, Results},
    log::Attack,
};

#[derive(Default)]
pub(super) struct Sandbox {
    pending: Option<usize>,
    key: Option<egui::Id>,
    index: usize,
    sample: usize,
    edit: Option<Wave>,
    selection: (bool, usize),
    baseline: Option<Results>,
    result: Option<Results>,
}
impl Sandbox {
    pub(super) fn open(&mut self, number: usize) {
        *self = Self {
            pending: Some(number.saturating_sub(1)),
            ..Default::default()
        };
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Panel,
        cat: &Catalog,
        tape: &Tape,
        game: &str,
        turn: i32,
        preview: bool,
    ) {
        let waves = tape
            .waves
            .iter()
            .filter(|w| w.left.turn == turn)
            .collect::<Vec<_>>();
        let request = self.pending.take();
        if waves.is_empty() {
            return;
        }
        let key = ui.id().with((game, turn, "combat lab"));
        egui::CollapsingHeader::new("Combat lab · Compare attacks and test changes")
            .id_salt(key)
            .default_open(preview)
            .open(request.map(|_| true))
            .show(ui, |ui| {
                if request.is_some() || preview {
                    ui.scroll_to_cursor(Some(egui::Align::Min));
                }
                let mut index = if self.key == Some(key) {
                    self.index
                } else {
                    request.unwrap_or(0).min(waves.len() - 1)
                };
                ui.horizontal_wrapped(|ui| {
                    for (i, w) in waves.iter().enumerate() {
                        ui.selectable_value(
                            &mut index,
                            i,
                            format!(
                                "Wave {} · {} vs {}",
                                i + 1,
                                if w.ours { "You" } else { "Partner" },
                                w.right.hero
                            ),
                        );
                    }
                });
                if self.key != Some(key) || self.index != index {
                    *self = Self {
                        key: Some(key),
                        index,
                        ..Default::default()
                    };
                }
                let w = waves[index];
                let hits = tape
                    .attacks
                    .iter()
                    .filter(|a| a.turn == turn && a.wave == index + 1 && a.ours == w.ours)
                    .collect::<Vec<_>>();
                let scenario=combat_lab::scenario(tape,w,&hits);
                let w=if let Some((alt,reason))=&scenario{
                    styled(ui,format!("Replay assumption · {reason}"),16.,HONEY);
                    ui.small("Uses later observations. Excluded from live estimates and accuracy checks.");
                    alt
                }else{w};
                self.inspect(ui, cat, w, &hits, key.with(index));
            });
    }
    fn inspect(
        &mut self,
        ui: &mut Panel,
        cat: &Catalog,
        w: &Wave,
        hits: &[&Attack],
        key: egui::Id,
    ) {
        if w.left.board.is_empty() || w.right.board.is_empty() {
            ui.small("Both boards are required.");
            return;
        }
        if let Some(reason) = combat::wave_issue(w) {
            styled(ui, format!("Unavailable · {reason}"), 16., HONEY);
            return;
        }
        if self.baseline.is_none() {
            self.baseline = combat_lab::analyze(w, cat, hits);
            if let Some(r) = &self.baseline {
                self.sample = r.best;
            }
        }
        let Some(base) = &self.baseline else { return };
        let original = self.edit.is_none();
        if let Some(i) = summary(ui, "Wave trials", base, original) {
            self.sample = i;
        }
        ui.horizontal_wrapped(|ui| {
            if self.edit.is_none() {
                if ui.button("Test changes").clicked() {
                    self.edit = Some(w.clone());
                }
            } else if ui.button("Reset to recording").clicked() {
                self.edit = None;
                self.result = None;
                self.sample = base.best;
            }
            ui.small("320 trials per wave · Changes stay in this lab.");
        });
        if let Some(alt) = &mut self.edit {
            let (enemy, slot) = &mut self.selection;
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(enemy, false, if w.ours { "You" } else { "Partner" });
                ui.selectable_value(enemy, true, "Enemy");
                let board = if *enemy {
                    &alt.right.board
                } else {
                    &alt.left.board
                };
                *slot = (*slot).min(board.len() - 1);
                egui::ComboBox::from_id_salt("lab card")
                    .width(245.)
                    .selected_text(format!("{} · {}", *slot + 1, board[*slot].name))
                    .show_ui(ui, |ui| {
                        for (i, c) in board.iter().enumerate() {
                            ui.selectable_value(
                                slot,
                                i,
                                format!("{} · {}  {}", i + 1, c.name, c.stats()),
                            );
                        }
                    });
            });
            let b = if *enemy {
                &mut alt.right.board
            } else {
                &mut alt.left.board
            };
            let c = &mut b[*slot];
            let mut run = false;
            ui.horizontal_wrapped(|ui| {
                let mut changed = ui
                    .add(
                        egui::DragValue::new(&mut c.attack)
                            .range(0..=1_000_000)
                            .clamp_existing_to_range(false)
                            .prefix("ATK "),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut c.health)
                            .range(1..=1_000_000)
                            .clamp_existing_to_range(false)
                            .prefix("HP "),
                    )
                    .changed();
                for (v, label) in [
                    (&mut c.taunt, "Taunt"),
                    (&mut c.divine_shield, "Shield"),
                    (&mut c.reborn, "Reborn"),
                    (&mut c.windfury, "Windfury"),
                    (&mut c.venomous, "Venomous"),
                ] {
                    changed |= ui.checkbox(v, label).changed();
                }
                if changed {
                    self.result = None;
                }
                run = ui.button("Run comparison").clicked();
            });
            if run {
                self.result = combat_lab::analyze(alt, cat, hits);
                if let Some(r) = &self.result {
                    self.sample = r.best;
                }
            }
            let Some(r) = &self.result else {
                ui.small("Run comparison to see the edited board’s trials.");
                return;
            };
            if let Some(i) = summary(ui, "Wave odds · edited", r, true) {
                self.sample = i;
            }
            styled(
                ui,
                format!(
                    "Win chance change   {:+.1} percentage points",
                    (r.counts[0] as f32 - base.counts[0] as f32) / 3.2
                ),
                16.,
                SILVER,
            );
        }
        let r = self.result.as_ref().unwrap_or(base);
        let w = self.edit.as_ref().unwrap_or(w);
        let sample = &mut self.sample;
        ui.horizontal_wrapped(|ui| {
            if !hits.is_empty()
                && ui
                    .button(format!(
                        "Closest opening · {}/{} pairs",
                        r.matched,
                        hits.len()
                    ))
                    .clicked()
            {
                *sample = r.best;
            }
            if ui.button("Previous").clicked() {
                *sample = (*sample + 319) % 320;
            }
            let mut n = *sample + 1;
            ui.add(egui::Slider::new(&mut n, 1..=320).text("of 320"));
            *sample = n - 1;
            if ui.button("Next").clicked() {
                *sample = (*sample + 1) % 320;
            }
        });
        let Some(sim) = combat::example_fight(w, cat, *sample) else {
            return;
        };
        let trial_key = key.with((*sample, self.edit.is_some()));
        ui.horizontal_wrapped(|ui| {
            tag(ui, "SIMULATION");
            styled(
                ui,
                sim.outcome,
                18.,
                match sim.outcome {
                    "Win" => AQUA,
                    "Loss" => ROSE,
                    _ => HONEY,
                },
            );
            rich(ui, format!("{} vs {}", w.left.hero, w.right.hero));
        });
        if !hits.is_empty() {
            let matched = combat_lab::prefix(&sim, hits);
            ui.small(format!("{matched} matching opening pairs by side and card name. Missing log events can shift the comparison."));
            let difference = combat_lab::stat_difference(&sim, hits);
            if let Some((_, message)) = &difference {
                styled(ui, message, 16., HONEY);
            }
            let strikes = sim
                .events
                .iter()
                .filter(|e| e.kind == "Strike")
                .collect::<Vec<_>>();
            ui.columns(2, |cols| {
                tag(&mut cols[0], "RECORDED ATTACKS");
                tag(&mut cols[1], "SIMULATED ATTACKS");
            });
            egui::ScrollArea::vertical()
                .max_height(136.)
                .id_salt(trial_key.with("pairs"))
                .show(ui, |ui| {
                    for i in 0..hits.len().max(strikes.len()) {
                        ui.columns(2, |cols| {
                            let a = hits
                                .get(i)
                                .map(|h| format!("{} → {}", h.attacker, h.defender));
                            let b = strikes.get(i).map(|e| {
                                format!(
                                    "{} · {}",
                                    if e.friendly {
                                        if w.ours { "You" } else { "Ally" }
                                    } else {
                                        "Enemy"
                                    },
                                    e.detail
                                )
                            });
                            for (col, value) in cols.iter_mut().zip([a, b]) {
                                styled(
                                    col,
                                    format!("{}   {}", i + 1, value.as_deref().unwrap_or("—")),
                                    15.,
                                    if difference.as_ref().is_some_and(|(n, _)| *n == i) {
                                        HONEY
                                    } else if i < matched {
                                        AQUA
                                    } else if i == matched {
                                        HONEY
                                    } else {
                                        MUTED
                                    },
                                );
                            }
                        });
                    }
                });
        }
        tag(ui, "SIMULATED EVENTS");
        egui::ScrollArea::vertical()
            .max_height(310.)
            .id_salt(trial_key)
            .show(ui, |ui| {
                for (i, e) in sim.events.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        let side = if e.friendly {
                            if w.ours { "You" } else { "Partner" }
                        } else {
                            "Enemy"
                        };
                        ui.add_sized(
                            [36., 20.],
                            egui::Label::new(Text::new(format!("{:02}", i + 1)).color(MUTED)),
                        );
                        ui.add_sized(
                            [70., 20.],
                            egui::Label::new(
                                Text::new(side)
                                    .color(if e.friendly { AQUA } else { ROSE })
                                    .strong(),
                            ),
                        );
                        ui.add_sized(
                            [99., 20.],
                            egui::Label::new(Text::new(e.kind).color(SILVER)),
                        );
                        rich(ui, &e.detail);
                    });
                }
            });
    }
}
fn summary(ui: &mut Panel, title: &str, r: &Results, active: bool) -> Option<usize> {
    let mut jump = None;
    ui.horizontal_wrapped(|ui| {
        tag(ui, title);
        for (i, label) in OUTCOMES.iter().enumerate() {
            if i >= 3 && r.counts[i] == 0 {
                continue;
            }
            let color = [AQUA, SILVER, ROSE, HONEY, HONEY][i];
            let text = Text::new(format!("{label}  {:.1}%", r.counts[i] as f32 / 3.2))
                .color(color)
                .strong();
            if active && let Some(n) = r.first[i] {
                if ui
                    .button(text)
                    .on_hover_text(format!("{} of 320 · View first example", r.counts[i]))
                    .clicked()
                {
                    jump = Some(n);
                }
            } else {
                ui.label(text);
            }
        }
    });
    jump
}
