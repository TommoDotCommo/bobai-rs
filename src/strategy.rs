//! Strategic preferences are bounded tie-breakers. Never assume a partner will take an action.
use crate::{
    model::*,
    planner::{Partner, fit, synergy, value},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Role {
    #[default]
    Unknown,
    Balanced,
    Carry,
    Support,
}
#[derive(Default)]
pub struct Strategy {
    pub role: Role,
    pub pivot: Option<(i32, String, String)>,
    pub urgent: bool,
    pub strength_note: String,
}
fn strength(cards: &[Card], cat: &Catalog) -> f64 {
    cards.iter().map(|c| value(c, cards, cat)).sum()
}
impl Strategy {
    pub fn new(s: &State, cat: &Catalog, partner: &Partner) -> Self {
        let urgent = s.hp() <= 15 || (s.damage_cap > 0 && s.hp() <= s.damage_cap);
        let mut out = Self {
            urgent,
            ..Default::default()
        };
        if let Some(ally) = partner.seen.filter(|a| {
            s.mode == "duos" && s.turn - a.turn == 1 && a.board.len() >= 4 && s.board.len() >= 4
        }) {
            let us = strength(&s.board, cat);
            let them = strength(&ally.board, cat);
            // Partner strength comes from last combat and may include temporary buffs.
            out.role = if us > them * 1.45 {
                Role::Carry
            } else if them > us * 1.65 {
                Role::Support
            } else {
                Role::Balanced
            };
            out.strength_note = format!(
                "Your board vs partner T{} · {}",
                ally.turn,
                match out.role {
                    Role::Carry => "you look stronger. Protect your scaling pieces.",
                    Role::Support => "partner looks stronger. Prioritize their triples.",
                    _ => "similar strength. Stagger upgrades.",
                }
            );
        }
        // A pivot needs an actual obtainable engine and supporting pieces already on board.
        if urgent || s.turn < 4 {
            return out;
        }
        let current = fit(&s.board, cat);
        let score = current.map_or(0, |x| x.1);
        let locked = current.is_some_and(|(b, _)| commitment(&s.board, b).committed);
        let mut best = score + if locked { 6 } else { 2 };
        for (hand, cards) in [(true, &s.hand), (false, &s.shop)] {
            for c in cards.iter().filter(|c| {
                c.minion() && c.safe_to_play() && (hand || (s.hand.len() < 10 && c.cost <= s.gold))
            }) {
                if !cat.builds.iter().any(|b| b.engines.contains(&c.name)) {
                    continue;
                }
                let mut board = s.board.clone();
                if board.len() == 7 {
                    let Some((i, _)) = board
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| {
                            crate::planner::sale_guard(s, v, current.map(|x| x.0)).is_none()
                        })
                        .min_by(|(_, a), (_, b)| {
                            value(a, &board, cat).total_cmp(&value(b, &board, cat))
                        })
                    else {
                        continue;
                    };
                    board.remove(i);
                }
                board.push(c.clone());
                let Some((b, n)) = fit(&board, cat) else {
                    continue;
                };
                if current.is_some_and(|(old, _)| old.name == b.name)
                    || n <= best
                    || synergy(c, b) != 5
                {
                    continue;
                }
                if board
                    .iter()
                    .filter(|v| v.entity_id != c.entity_id && synergy(v, b) > 0)
                    .count()
                    < 2
                {
                    continue;
                }
                best = n;
                out.pivot = Some((c.entity_id, b.name.clone(), c.name.clone()));
            }
        }
        out
    }
    pub fn level_bonus(&self, left: i32) -> f64 {
        if self.urgent && left < 3 {
            return -2.;
        }
        match self.role {
            Role::Carry if left >= 3 => 1.,
            Role::Support if left < 3 => -1.,
            _ => 0.,
        }
    }
    pub fn pass_bonus(&self) -> f64 {
        if self.urgent {
            return 0.;
        }
        match self.role {
            Role::Support => 2.,
            Role::Carry => -1.,
            _ => 0.,
        }
    }
    pub fn focus(&self) -> &'static str {
        if self.urgent {
            "Survive"
        } else {
            match self.role {
                Role::Carry => "Carry",
                Role::Support => "Support",
                Role::Balanced => "Share tempo",
                Role::Unknown => "Develop",
            }
        }
    }
}

pub fn budget(s: &State) -> Option<String> {
    let cost = s.tavern_upgrade_cost?;
    if cost < 0 || s.tavern_tier >= 6 {
        return None;
    }
    let refund = if s.hero.as_deref() == Some("Forest Warden Omu") {
        2
    } else {
        0
    };
    let next_cost = (cost - 1).max(0);
    let next_gold = (s.turn + 3).min(10) + s.income_bonus[0];
    let now = if s.gold >= cost {
        format!("now leaves {}g", s.gold - cost + refund)
    } else {
        format!("{}g short now", cost - s.gold)
    };
    let later = if next_gold >= next_cost {
        format!("~{}g left next turn", next_gold - next_cost + refund)
    } else {
        format!("~{}g short next turn", next_cost - next_gold)
    };
    Some(format!("Tier {} · {now} · {later}", s.tavern_tier + 1))
}

pub struct Counter {
    pub detail: String,
    pub shop_slot: Option<usize>,
}

/// Flag visible tech options without changing the planner's chosen action.
pub fn counter(s: &State, enemy: &crate::log::Seen) -> Option<Counter> {
    if s.phase != "recruit" || !(1..=2).contains(&(s.turn - enemy.turn)) || enemy.board.is_empty() {
        return None;
    }
    let board = &enemy.board;
    let shields = board.iter().filter(|c| c.divine_shield).count();
    let poison = board
        .iter()
        .filter(|c| c.venomous || c.poisonous || c.name == "Leeroy the Reckless")
        .count();
    let reborn = board.iter().filter(|c| c.reborn).count();
    let wall = board.iter().filter(|c| c.taunt).max_by_key(|c| c.health);
    let biggest = s.board.iter().map(|c| c.attack).max().unwrap_or(0);
    let available = |test: fn(&Card) -> bool| {
        s.shop.iter().position(|c| {
            c.minion()
                && test(c)
                && (0..100).contains(&c.cost)
                && c.cost <= s.gold
                && s.hand.len() < 10
        })
    };
    let (mut text, slot) = if reborn >= 2 || wall.is_some_and(|c| c.reborn) {
        (
            format!("Reborn ×{reborn} · Strip Reborn before the trade."),
            available(|c| c.name == "Sin'dorei Straight Shot"),
        )
    } else if poison >= 2 {
        (
            format!("Lethal trades ×{poison} · Favor shields or extra bodies."),
            available(|c| c.divine_shield || c.reborn),
        )
    } else if shields >= 2 {
        (
            format!("Shields ×{shields} · Break shields before committing large attacks."),
            available(|c| c.windfury && c.attack > 0),
        )
    } else {
        let c = wall.filter(|c| c.health >= 20 && c.health > biggest && !c.divine_shield)?;
        (
            format!("{} HP Taunt · Look for a lethal trade.", c.health),
            available(|c| c.venomous || c.poisonous || c.name == "Leeroy the Reckless"),
        )
    };
    if let Some(i) = slot {
        text += &format!(" Shop {} · {}", i + 1, s.shop[i].name);
    }
    Some(Counter {
        detail: format!("{} T{} · {text}", enemy.hero, enemy.turn),
        shop_slot: slot,
    })
}

#[derive(Debug, PartialEq)]
pub struct Commitment {
    pub cores: usize,
    pub support: usize,
    pub committed: bool,
}
pub fn commitment(board: &[Card], b: &Build) -> Commitment {
    let owned = |name: &&String| board.iter().any(|c| c.name == **name);
    let cores = b
        .engines
        .iter()
        .filter(owned)
        .collect::<std::collections::HashSet<_>>()
        .len();
    let support = b
        .support
        .iter()
        .filter(owned)
        .filter(|n| !b.engines.contains(n))
        .collect::<std::collections::HashSet<_>>()
        .len();
    Commitment {
        cores,
        support,
        committed: cores >= 2 || (cores == 1 && support >= 2),
    }
}

/// Estimate a repeat of observed stat growth only on a mostly stable warband.
pub fn growth(turn: i32, past: &crate::log::Seen, now: &crate::log::Seen) -> Option<String> {
    if !(1..=2).contains(&(turn - now.turn))
        || past.turn >= now.turn
        || now.hero != past.hero
        || now.board.len() < 4
        || past.board.len() < 4
    {
        return None;
    }
    let mut names = past.board.iter().map(|c| &c.name).collect::<Vec<_>>();
    let mut common = 0;
    for card in &now.board {
        if !card.name.is_empty()
            && let Some(i) = names.iter().position(|n| **n == card.name)
        {
            names.swap_remove(i);
            common += 1;
        }
    }
    if common * 3 < 2 * now.board.len().max(past.board.len()) {
        return Some(format!(
            "{} · T{} → T{} · Lineup changed. Recheck threats.",
            now.hero, past.turn, now.turn
        ));
    }
    let stats = |b: &crate::log::Seen| {
        b.board
            .iter()
            .map(|c| i64::from(c.attack) + i64::from(c.health))
            .sum::<i64>() as f64
    };
    let rate = (stats(now) - stats(past)) / (now.turn - past.turn) as f64;
    let projected = (stats(now) + rate * (turn - now.turn) as f64).max(0.);
    Some(format!(
        "{} · T{} → T{} · {rate:+.0} stats/turn · ~{projected:.0} at T{turn} if trend holds",
        now.hero, past.turn, now.turn
    ))
}

/// Unshielded neighbors that can die if an opening attack hits a Taunt.
/// This describes exposure, not the probability of the attack.
pub fn exposed(board: &[Card], attacker: &Card) -> Vec<usize> {
    if !crate::combat::splash_attacker(attacker) {
        return vec![];
    }
    board
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            if c.divine_shield || c.health <= 0 {
                return None;
            }
            board
                .iter()
                .enumerate()
                .any(|(j, t)| {
                    if !t.taunt || i.abs_diff(j) != 1 {
                        return false;
                    }
                    if attacker.name == "Wildfire Elemental" {
                        !t.divine_shield && attacker.attack.saturating_sub(t.health) >= c.health
                    } else {
                        attacker.attack >= c.health || attacker.poisonous
                    }
                })
                .then_some(i)
        })
        .collect()
}

pub struct Exposure {
    pub slots: Vec<usize>,
    pub detail: String,
}
pub fn exposure(s: &State, foe: &crate::log::Seen) -> Option<Exposure> {
    if s.phase != "recruit" || !(1..=2).contains(&(s.turn - foe.turn)) || s.board.len() < 2 {
        return None;
    }
    let (c, slots) = foe
        .board
        .iter()
        .filter(|c| crate::combat::splash_attacker(c))
        .map(|c| (c, exposed(&s.board, c)))
        .max_by_key(|(c, v)| (v.len(), c.attack))?;
    let risk = if !slots.is_empty() {
        let list = slots
            .iter()
            .map(|i| format!("B{}", i + 1))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{list} vulnerable beside Taunt.")
    } else if !s.board.iter().any(|c| c.taunt) {
        "No Taunt · spread key minions apart.".into()
    } else {
        "Keep shields or durable minions beside Taunt.".into()
    };
    Some(Exposure {
        slots,
        detail: format!(
            "{} T{} · {} ({} ATK) · {risk}",
            foe.hero, foe.turn, c.name, c.attack
        ),
    })
}
