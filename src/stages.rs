//! Replay uses only the observations actually present for this turn.
use super::*;
use bobai::coach::Attachment;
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
            left: "YOUR BOARD".into(),
            right: "HAND".into(),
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
        ui.horizontal_wrapped(|ui| {
            tag(ui, "COMBAT");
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
            AQUA,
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
            ui.label(Text::new(label).color(LILAC).size(15.))
                .on_hover_text(detail);
        }
    });
}

// Run just the selected sample. All earlier games with captured waves can
// use this, even when the original log and opening markers are gone.
pub(super) fn examples(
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
    if waves.is_empty() {
        return;
    }
    let key = ui.id().with((game, turn, "wave samples"));
    egui::CollapsingHeader::new("Explore simulated fights")
        .id_salt(key)
        .default_open(preview)
        .show(ui, |ui| example_ui(ui, cat, &waves, key));
}
fn example_ui(ui: &mut Panel, cat: &Catalog, waves: &[&Wave], key: egui::Id) {
    let (mut index, mut sample) = ui
        .data(|d| d.get_temp::<(usize, usize)>(key))
        .unwrap_or_default();
    index = index.min(waves.len() - 1);
    ui.horizontal_wrapped(|ui| {
        for (i, w) in waves.iter().enumerate() {
            ui.selectable_value(
                &mut index,
                i,
                format!(
                    "Wave {} · {}",
                    i + 1,
                    if w.ours { "You" } else { "Partner" }
                ),
            );
        }
    });
    let w = waves[index];
    if let Some(reason) = bobai::combat::wave_blockers(&w.left)
        .chain(bobai::combat::wave_blockers(&w.right))
        .next()
    {
        styled(
            ui,
            format!("Unavailable · {}", bobai::combat::blocker_detail(reason)),
            16.,
            HONEY,
        );
        ui.data_mut(|d| d.insert_temp(key, (index, sample)));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("Previous trial").clicked() {
            sample = (sample + 319) % 320;
        }
        let mut number = sample + 1;
        ui.add(egui::Slider::new(&mut number, 1..=320).text("of 320"));
        sample = number - 1;
        if ui.button("Next trial").clicked() {
            sample = (sample + 1) % 320;
        }
    });
    ui.data_mut(|d| d.insert_temp(key, (index, sample)));
    let output_id = egui::Id::new("latest wave example");
    let trial_key = key.with((index, sample));
    let cached = ui.data(|d| d.get_temp::<(egui::Id, Arc<bobai::combat::ExampleFight>)>(output_id));
    let sim = if let Some((_, cached)) = cached.filter(|(k, _)| *k == trial_key) {
        cached
    } else {
        let Some(example) = bobai::combat::example_fight(w, cat, sample) else {
            ui.small("Both boards are required.");
            return;
        };
        let result = Arc::new(example);
        ui.data_mut(|d| d.insert_temp(output_id, (trial_key, result.clone())));
        result
    };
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
    ui.small(
        "One possible outcome for this wave. See Recorded attacks for what happened in the game.",
    );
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
                    ui.add_sized([99., 20.], egui::Label::new(Text::new(e.kind).color(LILAC)));
                    rich(ui, &e.detail);
                });
            }
        });
}
