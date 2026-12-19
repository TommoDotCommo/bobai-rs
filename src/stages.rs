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
