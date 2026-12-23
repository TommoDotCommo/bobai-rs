//! Compare a single visible buy with the current board. Keep other slots fixed.
use crate::{
    combat,
    log::Seen,
    model::*,
    planner::{Partner, fit, sale_guard, value},
};
use rayon::prelude::*;

#[derive(Debug, PartialEq)]
pub struct Swap {
    pub shop: usize,
    pub outgoing: Option<usize>,
    pub team: bool,
    pub before: [i32; 3],
    pub after: [i32; 3],
}
impl Swap {
    pub fn delta(&self) -> i32 {
        self.after[0] - self.before[0]
    }
    pub fn label(&self) -> String {
        let mode = if self.team { "Duos" } else { "1v1" };
        let slot = self
            .outgoing
            .map(|i| format!("B{} ", i + 1))
            .unwrap_or_default();
        format!("{slot}{mode} {:+}pp", self.delta())
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PassTrial {
    pub shop: usize,
    pub keep_slot: Option<usize>,
    pub pass_slot: Option<usize>,
    pub base: [i32; 3],
    pub keep: [i32; 3],
    pub pass: [i32; 3],
}
impl PassTrial {
    pub fn summary(&self) -> String {
        if self.keep == self.pass && self.keep == self.base {
            return format!("All three · {}% win · {}% loss", self.base[0], self.base[2]);
        }
        format!(
            "Team win · Now {}% · Keep {}% · Pass {}%",
            self.base[0], self.keep[0], self.pass[0]
        )
    }
    pub fn detail(&self, price: i32) -> String {
        let slot = |i: Option<usize>| {
            i.map_or_else(|| "right end".into(), |i| format!("replace #{}", i + 1))
        };
        let mut detail = format!(
            "Keep {price}g ({}) · Pass {}g (ally {})",
            slot(self.keep_slot),
            price + 1,
            slot(self.pass_slot)
        );
        if self.keep != self.base || self.pass != self.base {
            detail += &format!(" · Loss {}% / {}%", self.keep[2], self.pass[2]);
        }
        detail
    }
    pub fn close(&self) -> bool {
        self.edge().abs() < 5 && (self.keep[2] - self.pass[2]).abs() < 5
    }
    pub fn edge(&self) -> i32 {
        self.pass[0] - self.keep[0]
    }
}
#[derive(Default)]
pub struct Comparisons {
    pub swaps: Vec<Swap>,
    pub passes: Vec<PassTrial>,
}

pub(crate) fn eligible_pass(c: &Card, ally: &Seen) -> bool {
    c.safe_to_play()
        && c.minion()
        && !c.golden
        && !c.ally_triple
        && !c.name.is_empty()
        && ally
            .board
            .iter()
            .filter(|x| !x.golden && x.name == c.name)
            .count()
            < 2
}

fn slots(s: &State, cat: &Catalog, manual: Option<&Build>) -> Vec<Option<usize>> {
    let build = manual.or_else(|| fit(&s.board, cat).map(|v| v.0));
    if s.board.len() == 7 {
        let mut list = s
            .board
            .iter()
            .enumerate()
            .filter(|(_, c)| sale_guard(s, c, build).is_none())
            .map(|(i, _)| Some(i))
            .collect::<Vec<_>>();
        list.sort_by(|a, b| {
            value(&s.board[a.unwrap()], &s.board, cat).total_cmp(&value(
                &s.board[b.unwrap()],
                &s.board,
                cat,
            ))
        });
        list
    } else {
        vec![None]
    }
}
fn place(board: &[Card], c: &Card, slot: Option<usize>) -> Vec<Card> {
    let mut next = board.to_vec();
    let mut incoming = c.clone();
    incoming.zone_position = (slot.unwrap_or(board.len()) + 1) as i32;
    if let Some(i) = slot {
        next[i] = incoming;
    } else {
        next.push(incoming);
    }
    next
}

pub fn compare(s: &State, cat: &Catalog, enemy: &Seen, partner: &Partner) -> Vec<Swap> {
    analyze(s, cat, enemy, partner).swaps
}

pub fn analyze(s: &State, cat: &Catalog, enemy: &Seen, partner: &Partner) -> Comparisons {
    let mut result = Comparisons::default();
    if s.phase != "recruit"
        || s.board.is_empty()
        || s.board.len() > 7
        || s.hand.len() >= 10
        || s.alternate
        || !s.choices.is_empty()
        || !enemy.usable(s.turn)
        || enemy.board.is_empty()
        || combat::omitted(&s.board, &enemy.board).is_some()
        || combat::wave_blockers(enemy).next().is_some()
    {
        return result;
    }
    let teams = partner.seen.zip(partner.rival).filter(|(ally, rival)| {
        s.mode == "duos"
            && s.next != s.next_partner
            && [*ally, *rival].iter().all(|v| {
                !v.board.is_empty()
                    && v.usable(s.turn)
                    && v.board.len() <= 7
                    && combat::wave_blockers(v).next().is_none()
            })
    });

    let home = slots(s, cat, None);
    if home.is_empty() {
        return result;
    }
    let away = teams
        .map(|(ally, _)| {
            slots(
                &State {
                    board: ally.board.clone(),
                    ..Default::default()
                },
                cat,
                partner.build,
            )
        })
        .unwrap_or_default();
    let odds = |board: &[Card], passed: Option<&[Card]>, n| {
        if let Some((ally, other)) = teams {
            let us = Seen {
                turn: s.turn,
                board: board.to_vec(),
                deity: s.deity,
                gems: s.gems,
                ..Default::default()
            };
            let adjusted;
            let partner = if let Some(cards) = passed {
                adjusted = Seen {
                    board: cards.to_vec(),
                    ..ally.clone()
                };
                &adjusted
            } else {
                ally
            };
            combat::duos_samples([&us, partner, enemy, other], cat, false, n)
        } else {
            let own = Seen {
                deity: s.deity,
                ..Default::default()
            };
            Some(combat::wave_odds(
                board,
                &enemy.board,
                cat,
                (s.gems, enemy.gems),
                n,
                (Some(&own), Some(enemy)),
            ))
        }
    };
    let offers: Vec<_> = (s.shop.iter().enumerate())
        .filter(|(_, c)| {
            c.minion() && (0..100).contains(&c.cost) && c.cost <= s.gold && s.copies(c) < 2
        })
        .collect();
    if offers.is_empty() {
        return result;
    }
    let (Some(start), Some(before)) = (odds(&s.board, None, 48), odds(&s.board, None, 400)) else {
        return result;
    };
    // The first of the best slots, however the work was split up.
    let best = |c: &Card, board: &[Card], slots: &[Option<usize>], pass: bool| {
        slots
            .par_iter()
            .filter_map(|&slot| {
                let next = place(board, c, slot);
                if combat::omitted(&next, &[]).is_some() {
                    return None;
                }
                let trial = if pass {
                    odds(&s.board, Some(&next), 48)
                } else {
                    odds(&next, None, 48)
                }?;
                Some((slot, next, trial))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .max_by_key(|(_, _, trial)| trial[0] - trial[2])
    };
    let compare = |&(shop, c): &(usize, &Card)| {
        let (slot, board, trial) = best(c, &s.board, &home, false)?;
        let change = trial[0] - start[0];
        let pass = teams.and_then(|(ally, _)| {
            if s.next <= 0 || s.next_partner <= 0 || c.cost >= s.gold || !eligible_pass(c, ally) {
                return None;
            }
            best(c, &ally.board, &away, true)
        });
        if change.abs() < 5 && pass.is_none() {
            return None;
        }
        let after = odds(&board, None, 400)?;
        let delta = after[0] - before[0];
        let swap = (change.abs() >= 5
            && delta.abs() >= 5
            && change.signum() == delta.signum()
            && (delta < 0 || after[2] <= before[2]))
            .then(|| Swap {
                shop,
                outgoing: slot,
                team: teams.is_some(),
                before,
                after,
            });
        let pass = pass.and_then(|(pass_slot, passed, _)| {
            Some(PassTrial {
                shop,
                keep_slot: slot,
                pass_slot,
                base: before,
                keep: after,
                pass: odds(&s.board, Some(&passed), 400)?,
            })
        });
        Some((swap, pass))
    };
    for (swap, pass) in offers.par_iter().filter_map(compare).collect::<Vec<_>>() {
        result.swaps.extend(swap);
        result.passes.extend(pass);
    }
    result.swaps.sort_by_key(|r| std::cmp::Reverse(r.delta()));
    result
        .passes
        .sort_by_key(|r| std::cmp::Reverse(r.edge().abs()));
    result
}
