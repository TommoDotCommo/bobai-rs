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
    for i in 0..SAMPLES {
        let sim = combat::example_fight(w, cat, i)?;
        let k = OUTCOMES.iter().position(|&o| o == sim.outcome)?;
        result.counts[k] += 1;
        result.first[k].get_or_insert(i);
        let n = prefix(&sim, hits);
        if n > result.matched {
            result.matched = n;
            result.best = i;
        }
    }
    Some(result)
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
