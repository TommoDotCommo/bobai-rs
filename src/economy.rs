//! Refresh estimates use only visible prices and the hero's standard buy price.
use crate::{coach::Tape, model::State, planner::refresh_price};
use serde::Serialize;

pub struct Budget {
    pub reserve: i32,
    pub rolls: i32,
    pub remaining: i32,
    pub crosses_reserve: bool,
}

impl Budget {
    pub fn new(s: &State) -> Self {
        let millhouse = s.hero.as_deref() == Some("Millhouse Manastorm");
        let reserve = if millhouse { 2 } else { 3 };
        let paid = crate::planner::paid_refresh_price(s);
        let remaining = s.gold.saturating_sub(refresh_price(s));
        let rolls = if s.gold < reserve {
            0
        } else {
            s.free_refreshes
                .max(0)
                .saturating_add((s.gold - reserve) / paid)
        };
        Self {
            reserve,
            rolls,
            remaining,
            crosses_reserve: s.gold >= reserve && remaining < reserve,
        }
    }
    pub fn hint(&self) -> String {
        if self.rolls > 0 {
            format!(
                "{} refresh{} left while keeping {}g",
                self.rolls,
                if self.rolls == 1 { "" } else { "es" },
                self.reserve
            )
        } else if self.remaining < 0 {
            "No affordable refresh".into()
        } else {
            format!(
                "{}g after refresh · below {}g buy price",
                self.remaining, self.reserve
            )
        }
    }
}

#[derive(Default, Serialize)]
pub struct Turn {
    pub turn: i32,
    pub first: usize,
    pub gold: i64,
    pub free: usize,
    pub buys: usize,
    pub passes: usize,
    pub rolls: usize,
    pub first_roll: Option<usize>,
    pub reserve_break: Option<usize>,
    pub triples: Vec<(usize, String)>,
}
impl Tape {
    pub fn economy(&self) -> Vec<Turn> {
        let mut turns = std::collections::BTreeMap::new();
        for (i, step) in self.steps.iter().enumerate() {
            let s = &step.state;
            if s.turn <= 0 {
                continue;
            }
            let t = turns.entry(s.turn).or_insert_with(|| Turn {
                turn: s.turn,
                first: i,
                ..Default::default()
            });
            match step.action.as_str() {
                "BUY" => t.buys += 1,
                "PASS" => t.passes += 1,
                "ROLL" => {
                    t.first_roll.get_or_insert(i);
                    t.rolls += 1;
                    let price = refresh_price(s);
                    t.gold += i64::from(price);
                    t.free += usize::from(price == 0);
                    if Budget::new(s).crosses_reserve {
                        t.reserve_break.get_or_insert(i);
                    }
                    for c in &s.shop {
                        if !c.name.is_empty()
                            && (0..100).contains(&c.cost)
                            && c.cost <= s.gold
                            && s.copies(c) >= 2
                            && !t.triples.iter().any(|(j, name)| *j == i && *name == c.name)
                        {
                            t.triples.push((i, c.name.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        turns.into_values().collect()
    }
}
