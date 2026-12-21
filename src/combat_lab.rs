//! Compare one captured wave against the same deterministic trials as Validation.
use crate::{
    combat::{self, ExampleFight},
    log::{Attack, Wave},
    model::Catalog,
};

pub const SAMPLES: usize = 320;
pub const OUTCOMES: [&str; 5] = ["Win", "Tie", "Loss", "Stalemate", "Attack limit"];

pub fn card_name(body: &str) -> Option<&str> {
    body.match_indices(' ').rev().find_map(|(i, _)| {
        let (a, h) = body[i + 1..].split_whitespace().next()?.split_once('/')?;
        (i > 0 && a.parse::<i32>().is_ok() && h.parse::<i32>().is_ok()).then_some(&body[..i])
    })
}

fn recorded(raw: &str) -> Option<&str> {
    card_name(raw.split_once(" · ")?.1)
}

pub fn prefix(sim: &ExampleFight, hits: &[&Attack]) -> usize {
    sim.events
        .iter()
        .filter(|e| e.kind == "Strike")
        .zip(hits)
        .take_while(|(e, h)| {
            let Some((a, b)) = e.detail.split_once(" → ") else {
                return false;
            };
            e.friendly == h.friendly
                && recorded(&h.attacker).is_some_and(|n| Some(n) == card_name(a))
                && recorded(&h.defender).is_some_and(|n| Some(n) == card_name(b))
        })
        .count()
}

/// Compare stats only while the same named minions are exchanging attacks.
/// The game can log target confirmation at a different point in a trigger chain.
pub fn stat_difference(sim: &ExampleFight, hits: &[&Attack]) -> Option<(usize, String)> {
    for (i, (e, h)) in sim
        .events
        .iter()
        .filter(|e| e.kind == "Strike")
        .zip(hits)
        .take(prefix(sim, hits))
        .enumerate()
    {
        let (a, b) = e.detail.split_once(" → ")?;
        for (raw, model) in [(&h.attacker, a), (&h.defender, b)] {
            let name = recorded(raw)?;
            let logged = raw
                .split_once(" · ")?
                .1
                .strip_prefix(name)?
                .split_whitespace()
                .next()?;
            let predicted = model.strip_prefix(name)?.trim();
            if logged != predicted {
                return Some((
                    i,
                    format!(
                        "Attack {} · {name} · recorded {logged} · simulated {predicted}",
                        i + 1
                    ),
                ));
            }
        }
    }
    None
}

#[derive(Default)]
pub struct Results {
    pub counts: [usize; 5],
    pub first: [Option<usize>; 5],
    pub best: usize,
    pub matched: usize,
}
pub fn analyze(w: &Wave, cat: &Catalog, hits: &[&Attack]) -> Option<Results> {
    let mut result = Results::default();
    let mut best_stats = 0;
    for i in 0..SAMPLES {
        let sim = combat::example_fight(w, cat, i)?;
        let k = OUTCOMES.iter().position(|&o| o == sim.outcome)?;
        result.counts[k] += 1;
        result.first[k].get_or_insert(i);
        let n = prefix(&sim, hits);
        let stats = if n >= result.matched && n > 0 {
            stat_difference(&sim, hits).map_or(n, |(i, _)| i)
        } else {
            0
        };
        if (n, stats) > (result.matched, best_stats) {
            best_stats = stats;
            result.matched = n;
            result.best = i;
        }
    }
    Some(result)
}

/// Conditional replay only. Never feed future cards or attack observations
/// back into the recording, the validation score, or a live recommendation.
pub fn scenario(t: &crate::coach::Tape, w: &Wave, hits: &[&Attack]) -> Option<(Wave, String)> {
    combat::wave_issue(w)?;
    let turn = w.left.turn;
    let mut alt = w.clone();
    let mut notes = Vec::new();
    for (friendly, b) in [(true, &mut alt.left), (false, &mut alt.right)] {
        let observed = hits
            .iter()
            .map(|h| {
                if h.friendly == friendly {
                    h.attacker.as_str()
                } else {
                    h.defender.as_str()
                }
            })
            .collect::<Vec<_>>();
        if !b
            .board
            .iter()
            .any(|c| c.name == "Ancestral Automaton" || c.automaton_count.is_some())
            && b.board.iter().any(|c| {
                c.combat.assemblers != [0, 0]
                    || matches!(c.name.as_str(), "Auto Assembler" | "Prototype Builder")
            })
            && let Some(desc) = observed
                .iter()
                .find(|s| recorded(s) == Some("Ancestral Automaton"))
            && let Some((_, body)) = desc.split_once(" · ")
            && (body == "Ancestral Automaton 3/4"
                || body.starts_with("Ancestral Automaton 3/4 ") && !body.contains('★')
                || body.starts_with("Ancestral Automaton 6/8 ★"))
        {
            for c in &mut b.board {
                if c.combat.assemblers != [0, 0]
                    || matches!(c.name.as_str(), "Auto Assembler" | "Prototype Builder")
                {
                    c.automaton_count = Some(0);
                }
            }
            notes.push(format!(
                "{} · assume zero prior Automatons based on {body}",
                b.hero
            ));
        }
        let fest = |c: &&crate::model::Card| {
            matches!(c.name.as_str(), "Timewarped Festergut" | "Festergut")
        };
        if !friendly
            || !w.ours
            || b.board.iter().filter(fest).count() != 1
            || b.board.iter().any(|c| {
                matches!(c.name.as_str(), "Monstrous Macaw" | "Titus Rivendare")
                    || (fest(&c) && (c.golden || c.reborn))
            })
        {
            continue;
        }
        let previous = t.steps.iter().rev().find(|s| s.state.turn == turn)?;
        let next = t.steps.iter().find(|s| s.state.turn == turn + 1)?;
        let mut candidates = next.state.hand.iter().filter(|c| {
            c.entity_id > 0
                && c.is("UNDEAD")
                && !c.golden
                && c.health > 0
                && !previous
                    .state
                    .hand
                    .iter()
                    .chain(&previous.state.board)
                    .any(|a| a.entity_id == c.entity_id)
                && combat::unsupported(std::slice::from_ref(*c))
                    .next()
                    .is_none()
                && observed.iter().any(|d| {
                    d.split_once(" · ")
                        .is_some_and(|(_, body)| body == format!("{} {}", c.name, c.stats()))
                })
        });
        let mut c = candidates.next()?.clone();
        if candidates.next().is_some() {
            return None;
        }
        notes.push(format!(
            "Festergut · assume {} {} from the next hand",
            c.name,
            c.stats()
        ));
        c.attack -= c.undead_bonus.unwrap_or(0);
        if c.attack < 0 {
            return None;
        }
        b.creation = Some(Box::new(c));
    }
    (!notes.is_empty() && combat::wave_issue(&alt).is_none()).then(|| (alt, notes.join(" · ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{log::Attack, model::Card};
    fn wave() -> Wave {
        let mut w = Wave::default();
        w.left.board.push(Card {
            name: "Friendly 2".into(),
            attack: 5,
            health: 4,
            ..Default::default()
        });
        w.right.board.push(Card {
            name: "Wintergrasp Ghoul".into(),
            attack: 1,
            health: 3,
            ..Default::default()
        });
        w
    }
    #[test]
    fn matching_uses_direction_and_names_and_stops_at_first_difference() {
        let cat = Catalog::default();
        let w = wave();
        let mut hit = Attack {
            friendly: true,
            attacker: "You 1 · Friendly 2 15/4 ★".into(),
            defender: "Enemy 3 · Wintergrasp Ghoul 129/32 T S R".into(),
            ..Default::default()
        };
        let r = analyze(&w, &cat, &[&hit]).unwrap();
        assert_eq!(r.counts, [320, 0, 0, 0, 0]);
        assert_eq!(r.matched, 1);
        let sim = combat::example_fight(&w, &cat, r.best).unwrap();
        assert_eq!(prefix(&sim, &[&hit, &hit]), 1);
        assert_eq!(
            stat_difference(&sim, &[&hit]).unwrap().1,
            "Attack 1 · Friendly 2 · recorded 15/4 · simulated 5/4"
        );
        hit.attacker = "You 1 · Friendly 2 5/4 ★".into();
        hit.defender = "Enemy 1 · Wintergrasp Ghoul 1/3".into();
        assert!(stat_difference(&sim, &[&hit]).is_none());
        hit.friendly = false;
        assert_eq!(prefix(&sim, &[&hit]), 0);
        hit.friendly = true;
        hit.defender = "Enemy 1 · Skeleton 6/1".into();
        assert_eq!(prefix(&sim, &[&hit]), 0);
        hit.defender.clear();
        assert_eq!(prefix(&sim, &[&hit]), 0);
    }
    #[test]
    fn missing_effect_and_missing_counter_have_distinct_explanations() {
        let mut w = wave();
        w.left.board[0].deathrattle = true;
        assert_eq!(
            combat::wave_issue(&w).unwrap(),
            "Friendly 2 · unidentified Deathrattle"
        );
        w.left.board[0].combat.assemblers = [1, 0];
        assert!(
            combat::wave_issue(&w)
                .unwrap()
                .contains("Automaton count unknown")
        );
        w.left.board[0].automaton_count = Some(0);
        assert!(combat::wave_issue(&w).is_none());
    }

    #[test]
    fn observed_automaton_is_a_scenario_only() {
        let mut w = wave();
        w.left.board[0].combat.assemblers = [1, 0];
        let mut h = Attack {
            attacker: "You 1 · Ancestral Automaton 3/4".into(),
            friendly: true,
            ..Default::default()
        };
        let t = crate::coach::Tape::default();
        let (alt, _) = scenario(&t, &w, &[&h]).unwrap();
        assert!(combat::wave_issue(&w).is_some());
        assert!(combat::wave_issue(&alt).is_none());
        h.friendly = false;
        assert!(scenario(&t, &w, &[&h]).is_none());
        h.friendly = true;
        h.attacker = "You 1 · Ancestral Automaton 3/40".into();
        assert!(scenario(&t, &w, &[&h]).is_none());
    }
    #[test]
    fn creation_requires_unique_matching_new_hand_card() {
        let mut w = wave();
        w.ours = true;
        w.left.board[0].name = "Timewarped Festergut".into();
        let h = Attack {
            attacker: "You 1 · Foul Egg 6/6".into(),
            friendly: true,
            ..Default::default()
        };
        let mut t = crate::coach::Tape::default();
        t.steps.push(Default::default());
        let mut next = crate::coach::Step::default();
        next.state.turn = 1;
        let c = Card {
            name: "Foul Egg".into(),
            entity_id: 9,
            attack: 6,
            health: 6,
            tribes: vec!["UNDEAD".into()],
            undead_bonus: Some(1),
            ..Default::default()
        };
        next.state.hand.push(c.clone());
        t.steps.push(next);
        let (alt, _) = scenario(&t, &w, &[&h]).unwrap();
        assert!(combat::wave_issue(&w).is_some());
        assert_eq!(alt.left.creation.as_ref().unwrap().attack, 5);
        assert!(
            serde_json::from_slice::<Wave>(&serde_json::to_vec(&alt).unwrap())
                .unwrap()
                .left
                .creation
                .is_none()
        );
        t.steps[1].state.hand.push(Card { entity_id: 10, ..c });
        assert!(scenario(&t, &w, &[&h]).is_none());
    }
    #[test]
    fn alternate_board_does_not_change_recording_or_bypass_blockers() {
        let cat = Catalog::default();
        let w = wave();
        let mut alt = w.clone();
        alt.right.board[0].divine_shield = true;
        alt.right.board[0].attack = 10;
        assert_eq!(analyze(&alt, &cat, &[]).unwrap().counts[2], SAMPLES);
        assert_eq!(analyze(&w, &cat, &[]).unwrap().counts[0], SAMPLES);
        alt.left.board[0].deathrattle = true;
        assert!(analyze(&alt, &cat, &[]).is_none());
        alt.left.board.clear();
        assert!(analyze(&alt, &cat, &[]).is_none());
    }
}
