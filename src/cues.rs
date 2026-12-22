//! Turn advice into marks on the table, so the next move is seen, not read.
use crate::{
    model::*,
    planner::Action,
    table::{BOARD, HAND, SHOP, Spot},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Do this.
    Go,
    /// This leaves the board.
    Lose,
    /// Something is affected or moved.
    Touch,
    /// Rare. Do not scroll past it.
    Rare,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Ring(Spot, Tone),
    Arrow(Spot, Spot, Tone),
    /// The card at the place where it should land.
    Ghost(Spot, String),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub mark: Mark,
    /// One is the move to make now. Later steps are drawn quietly.
    pub step: u8,
}

fn spot(s: &State, id: i32) -> Option<Spot> {
    if id == 0 {
        return None;
    }
    [(SHOP, &s.shop), (BOARD, &s.board), (HAND, &s.hand)]
        .into_iter()
        .find_map(|(zone, cards)| {
            let c = cards.iter().find(|c| c.entity_id == id)?;
            (c.zone_position > 0).then_some(Spot::Card {
                zone,
                slot: c.zone_position,
                count: cards.len(),
            })
        })
}
/// Marks for one step on the table as it stands now.
fn marks(s: &State, a: &Action) -> Vec<Mark> {
    let own = spot(s, a.target_entity_id);
    let target = spot(s, a.effect_target_entity_id);
    let mut out = vec![];
    match a.kind {
        "BUY" => out.extend(own.map(|at| Mark::Ring(at, Tone::Go))),
        "SELL" => {
            out.extend(own.map(|at| Mark::Ring(at, Tone::Lose)));
        }
        "PLAY" => {
            let (Some(from), Some(c)) = (own, s.get(a.target_entity_id)) else {
                return out;
            };
            if !matches!(from, Spot::Card { zone: HAND, .. }) {
                return out;
            }
            if c.minion() && s.board.len() < 7 {
                let land = Spot::Card {
                    zone: BOARD,
                    slot: s.board.len() as i32 + 1,
                    count: s.board.len(),
                };
                out.push(Mark::Arrow(from, land, Tone::Go));
                out.push(Mark::Ghost(land, c.card_id.clone()));
                if let Some(to) = target {
                    out.push(Mark::Ring(to, Tone::Touch));
                }
            } else if let Some(to) = target {
                out.push(Mark::Arrow(from, to, Tone::Go));
                out.push(Mark::Ring(to, Tone::Touch));
            }
        }
        "LEVEL" => out.push(Mark::Ring(Spot::Upgrade, Tone::Go)),
        "ROLL" => out.push(Mark::Ring(Spot::Refresh, Tone::Go)),
        "FREEZE" => {
            out.push(Mark::Ring(Spot::Freeze, Tone::Go));
            out.extend(own.map(|at| Mark::Ring(at, Tone::Touch)));
        }
        "POWER" => {
            out.push(Mark::Ring(Spot::Power, Tone::Go));
            if let Some(to) = target {
                out.push(Mark::Arrow(Spot::Power, to, Tone::Go));
            }
        }
        "ACTIVATE" => {
            if let Some(at) = own {
                out.push(Mark::Ring(at, Tone::Go));
                if let Some(to) = target {
                    out.push(Mark::Arrow(at, to, Tone::Go));
                }
            }
        }
        _ => {}
    }
    out
}
fn place(m: &Mark) -> Spot {
    match m {
        Mark::Ring(at, _) | Mark::Ghost(at, _) | Mark::Arrow(at, ..) => *at,
    }
}
/// Playing a card right after buying it is one thought, not two steps.
pub fn implied(plan: &[Action], i: usize) -> bool {
    i > 0
        && plan[i].kind == "PLAY"
        && plan[i - 1].kind == "BUY"
        && plan[i].target_entity_id > 0
        && plan[i].target_entity_id == plan[i - 1].target_entity_id
}
/// The first three steps worth showing, as places in the plan.
pub fn steps(plan: &[Action]) -> impl Iterator<Item = usize> {
    (0..plan.len()).filter(|&i| !implied(plan, i)).take(3)
}
/// The plan as marks. A swap of board places is shown once nothing else is left.
pub fn cues(s: &State, plan: &[Action], swap: Option<(usize, usize)>) -> Vec<Cue> {
    if s.phase != "recruit" || s.alternate || !s.choices.is_empty() || !s.valid() {
        return vec![];
    }
    let mut out: Vec<Cue> = vec![];
    for (n, i) in steps(plan).enumerate() {
        let step = n as u8 + 1;
        // What a refresh brings is unknown, so nothing after it has a place yet.
        if i > 0 && plan[i - 1].kind == "ROLL" {
            break;
        }
        for mark in marks(s, &plan[i]) {
            // Later steps get one quiet ring. Never mark a place twice.
            let quiet = step > 1;
            if quiet
                && (!matches!(mark, Mark::Ring(_, Tone::Go | Tone::Lose))
                    || out.iter().any(|c| place(&c.mark) == place(&mark)))
            {
                continue;
            }
            out.push(Cue { mark, step });
        }
    }
    if out.is_empty()
        && let Some((from, to)) = swap.filter(|(a, b)| a != b)
    {
        let count = s.board.len();
        let at = |i: usize| Spot::Card {
            zone: BOARD,
            slot: i as i32 + 1,
            count,
        };
        if from < count && to < count {
            out.push(Cue {
                mark: Mark::Ring(at(from), Tone::Touch),
                step: 1,
            });
            out.push(Cue {
                mark: Mark::Arrow(at(from), at(to), Tone::Touch),
                step: 1,
            });
        }
    }
    out
}
/// A shop card that must not be rolled away unseen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rare {
    pub entity: i32,
    pub spot: Spot,
    /// Finishes a triple. Otherwise it is a key card of the pinned build.
    pub triple: bool,
}
/// Shop cards that finish a triple or that the pinned build is built around.
/// These flash after a refresh, because fast rolling is how they get missed.
pub fn rare(s: &State, pin: Option<&Build>) -> Vec<Rare> {
    if s.phase != "recruit" || s.alternate || !s.choices.is_empty() || !s.valid() {
        return vec![];
    }
    s.shop
        .iter()
        .filter(|c| c.minion() && c.zone_position > 0)
        .filter_map(|c| {
            let triple = s.copies(c) >= 2 || c.ally_triple;
            let key = pin.is_some_and(|b| {
                b.engines.contains(&c.name) && s.owned().all(|o| o.name != c.name)
            });
            (triple || key).then_some(Rare {
                entity: c.entity_id,
                spot: Spot::Card {
                    zone: SHOP,
                    slot: c.zone_position,
                    count: s.shop.len(),
                },
                triple,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(id: i32, pos: i32, name: &str) -> Card {
        Card {
            entity_id: id,
            zone_position: pos,
            name: name.into(),
            card_id: format!("C{id}"),
            card_type: "MINION".into(),
            ..Default::default()
        }
    }
    fn state() -> State {
        State {
            phase: "recruit".into(),
            shop: vec![card(1, 1, "A"), card(2, 2, "B"), card(3, 3, "C")],
            board: vec![card(11, 1, "A"), card(12, 2, "D")],
            hand: vec![card(21, 1, "A"), card(22, 2, "E")],
            ..Default::default()
        }
    }
    fn step(kind: &'static str, id: i32, target: i32) -> Action {
        Action {
            kind,
            target_entity_id: id,
            effect_target_entity_id: target,
            ..Default::default()
        }
    }
    #[test]
    fn the_first_step_is_loud_and_later_ones_are_single_rings() {
        let s = state();
        let plan = [step("PLAY", 22, 0), step("SELL", 12, 0), step("BUY", 2, 0)];
        let c = cues(&s, &plan, Some((0, 1)));
        assert_eq!(c.iter().filter(|c| c.step == 1).count(), 2);
        assert_eq!(c.iter().filter(|c| c.step > 1).count(), 2);
        assert!(matches!(c[0].mark, Mark::Arrow(..)));
        assert!(matches!(c[2].mark, Mark::Ring(_, Tone::Lose)));
    }
    #[test]
    fn playing_what_was_just_bought_is_not_a_step_of_its_own() {
        let s = state();
        let plan = [
            step("BUY", 2, 0),
            step("PLAY", 2, 0),
            step("BUY", 3, 0),
            step("PLAY", 21, 0),
        ];
        assert_eq!(steps(&plan).collect::<Vec<_>>(), [0, 2, 3]);
        let c = cues(&s, &plan, None);
        assert_eq!(c.iter().map(|c| c.step).collect::<Vec<_>>(), [1, 2]);
    }
    #[test]
    fn a_played_minion_lands_after_the_last_one() {
        let s = state();
        let c = cues(&s, &[step("PLAY", 22, 11)], None);
        let land = Spot::Card {
            zone: BOARD,
            slot: 3,
            count: 2,
        };
        assert!(c.iter().any(|c| c.mark == Mark::Ghost(land, "C22".into())));
        assert!(
            c.iter()
                .any(|c| matches!(c.mark, Mark::Ring(Spot::Card { slot: 1, .. }, Tone::Touch)))
        );
    }
    #[test]
    fn nothing_is_marked_after_an_unknown_shop() {
        let s = state();
        let c = cues(&s, &[step("ROLL", 0, 0), step("BUY", 2, 0)], None);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].mark, Mark::Ring(Spot::Refresh, Tone::Go));
    }
    #[test]
    fn a_swap_waits_until_the_plan_is_done() {
        let s = state();
        assert_eq!(cues(&s, &[step("END_TURN", 0, 0)], Some((1, 0))).len(), 2);
        let busy = cues(&s, &[step("LEVEL", 0, 0)], Some((1, 0)));
        assert_eq!(busy.len(), 1);
        assert!(cues(&s, &[step("END_TURN", 0, 0)], Some((1, 9))).is_empty());
        let fight = State {
            phase: "combat".into(),
            ..state()
        };
        assert!(cues(&fight, &[step("LEVEL", 0, 0)], None).is_empty());
    }
    #[test]
    fn triples_and_missing_key_cards_are_rare() {
        let s = state();
        let slots = |pin: Option<&Build>| {
            rare(&s, pin)
                .into_iter()
                .map(|r| match r.spot {
                    Spot::Card { slot, .. } => (slot, r.triple),
                    _ => (0, false),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(slots(None), [(1, true)]);
        let build = Build {
            name: "X".into(),
            tribe: String::new(),
            engines: vec!["C".into(), "D".into()],
            support: vec!["B".into()],
            tactic: String::new(),
            guide: String::new(),
        };
        assert_eq!(slots(Some(&build)), [(1, true), (3, false)]);
    }
}
