//! Timewarped Tavern baskets. Unspent Chronum disappears, so cards are compared
//! as complete purchases instead of one at a time.
use crate::{model::*, planner};

/// Reported finishes barely differ by price, so a point of Chronum has the same
/// base worth on any card. Everything else is a deviation from similar cards.
const CHRONUM: f64 = 4.;

#[derive(Clone, Debug, Default)]
pub struct Basket {
    pub ids: Vec<i32>,
    pub cost: i32,
    pub score: f64,
    pub reasons: Vec<String>,
}

fn body(d: &Def) -> Card {
    Card {
        card_id: d.card_id.clone(),
        name: d.name.clone(),
        card_type: d.card_type.clone(),
        tier: d.tier,
        cost: d.cost,
        attack: d.attack,
        health: d.health,
        tribes: d.tribes.clone(),
        taunt: d.has("TAUNT"),
        divine_shield: d.has("DIVINE_SHIELD"),
        reborn: d.has("REBORN"),
        windfury: d.has("WINDFURY"),
        venomous: d.has("VENOMOUS"),
        ..Default::default()
    }
}

/// Mean board value of Timewarped minions sharing this card's price and tier.
fn typical(c: &Card, s: &State, cat: &Catalog) -> Option<f64> {
    let values = cat
        .cards
        .values()
        .filter(|d| {
            d.card_type == "MINION"
                && d.cost == c.cost
                && d.tier == c.tier
                && d.name.starts_with("Timewarped ")
                && !d.card_id.ends_with("_G")
        })
        .map(|d| planner::value(&body(d), &s.board, cat))
        .collect::<Vec<_>>();
    (values.len() >= 5).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// Placement evidence in points. Solo only at source, so Duos gets half weight.
fn evidence(c: &Card, s: &State, cat: &Catalog) -> Option<(f64, f64)> {
    let (avg, n) = *cat.warp_samples.get(&c.card_id)?;
    let shrunk = (4. - avg) * n as f64 / (n as f64 + 60.);
    let weight = if s.mode == "solo" { 4. } else { 2. };
    Some((avg, (shrunk * weight).clamp(-3., 3.)))
}

fn score(c: &Card, s: &State, cat: &Catalog, rank: usize) -> (f64, String) {
    let mut points = c.cost as f64 * CHRONUM;
    let mut reasons = vec![];
    if c.minion() {
        let worth = planner::value(c, &s.board, cat);
        if let Some(mean) = typical(c, s, cat) {
            points += (worth - mean).clamp(-8., 8.) * 0.6;
        }
        if let Some((b, _)) = planner::fit(&s.board, cat) {
            let fit = planner::synergy(c, b);
            points += fit as f64 * 0.6;
            if fit > 0 {
                reasons.push(format!("Fits {}", b.name));
            }
        }
        // A second minion competes with the next weakest body, not the same one.
        if s.board.len() + rank >= 7 {
            let build = planner::fit(&s.board, cat).map(|x| x.0);
            let mut weakest = s
                .board
                .iter()
                .filter(|v| planner::sale_guard(s, v, build).is_none())
                .map(|v| planner::value(v, &s.board, cat))
                .collect::<Vec<_>>();
            weakest.sort_by(f64::total_cmp);
            let index = (s.board.len() + rank).saturating_sub(7);
            match weakest.get(index) {
                Some(old) if worth > *old => reasons.push("Upgrades your weakest slot".into()),
                Some(_) => {
                    points -= 2.;
                    reasons.push("Board is already stronger".into());
                }
                None => {
                    points -= 3.;
                    reasons.push("No free slot".into());
                }
            }
        }
    }
    if let Some((avg, bonus)) = evidence(c, s, cat) {
        points += bonus;
        reasons.push(format!("{avg:.2} avg in Solo"));
    }
    (points, reasons.join(", "))
}

/// Every affordable purchase, best first. Leftover Chronum earns nothing.
pub fn baskets(s: &State, cat: &Catalog) -> Vec<Basket> {
    if !s.alternate || s.choices.len() > 8 {
        return vec![];
    }
    let room = 10usize.saturating_sub(s.hand.len());
    let fits = priced(s, cat, room);
    if !fits.is_empty() {
        return fits;
    }
    // Still rank the shop with a full hand. The player can make room first.
    let mut all = priced(s, cat, usize::MAX);
    for b in &mut all {
        if let Some(first) = b.reasons.first_mut() {
            *first = if first.is_empty() {
                "Make room in hand first".into()
            } else {
                format!("Make room in hand first, {first}")
            };
        }
    }
    all
}
fn priced(s: &State, cat: &Catalog, room: usize) -> Vec<Basket> {
    let mut out = vec![];
    for mask in 1u32..(1 << s.choices.len()) {
        let cards = s
            .choices
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, c)| c)
            .collect::<Vec<_>>();
        let cost = cards.iter().map(|c| c.cost).sum::<i32>();
        let held = cards.iter().filter(|c| !instant(c, cat)).count();
        if cost > s.gold || held > room || cards.iter().any(|c| c.cost < 0) {
            continue;
        }
        let mut scored = cards
            .iter()
            .map(|c| (*c, score(c, s, cat, 0)))
            .collect::<Vec<_>>();
        // Buy the stronger card first in case the turn ends early.
        scored.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        let mut basket = Basket {
            cost,
            ..Default::default()
        };
        let mut minions = 0;
        for (c, first) in scored {
            let (points, reason) = if minions > 0 && c.minion() {
                score(c, s, cat, minions)
            } else {
                first
            };
            minions += usize::from(c.minion());
            basket.score += points;
            basket.ids.push(c.entity_id);
            basket.reasons.push(reason);
        }
        out.push(basket);
    }
    out.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| b.cost.cmp(&a.cost))
            .then_with(|| a.ids.cmp(&b.ids))
    });
    out
}

/// Cards that never occupy a hand slot.
fn instant(c: &Card, cat: &Catalog) -> bool {
    cat.description(c)
        .is_some_and(|d| d.text.replace('\n', " ").contains("Casts When Bought"))
}

pub fn label(s: &State, b: &Basket) -> String {
    b.ids
        .iter()
        .filter_map(|id| s.get(*id))
        .map(|c| c.name.trim_start_matches("Timewarped ").to_string())
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Rank single cards by the best basket that contains them.
pub fn ranked<'a>(s: &'a State, cat: &Catalog) -> Vec<planner::Offer<'a>> {
    let all = baskets(s, cat);
    let mut out: Vec<planner::Offer> = vec![];
    for b in &all {
        for (id, why) in b.ids.iter().zip(&b.reasons) {
            if out.iter().any(|o| o.card.entity_id == *id) {
                continue;
            }
            let Some(card) = s.choices.iter().find(|c| c.entity_id == *id) else {
                continue;
            };
            let mut reason = if b.ids.len() > 1 {
                format!("Best as {}", label(s, b))
            } else {
                "Best alone".into()
            };
            if !why.is_empty() {
                reason += &format!(" · {why}");
            }
            out.push(planner::Offer::new(card, reason, b.score));
        }
    }
    out
}
