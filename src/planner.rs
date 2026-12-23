//! Bounded recruit search. Unknown reveals terminate a line.
use crate::{combat, model::*};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    #[serde(rename = "type")]
    #[serde(skip)]
    pub comparison: crate::decision::Comparison,
    pub kind: &'static str,
    #[serde(skip)]
    pub income: [i32; 2],
    pub target_entity_id: i32,
    pub effect_target_entity_id: i32,
    pub cost: i32,
    pub text: String,
    pub detail: String,
}
pub(crate) fn action(kind: &'static str, c: &Card, cost: i32) -> Action {
    let zone = match kind {
        "BUY" | "FREEZE" => "Shop",
        "PLAY" | "PASS" => "Hand",
        "PICK" => "Offer",
        _ => "Board",
    };
    let verb = match kind {
        "BUY" => "Buy",
        "FREEZE" => "Freeze for",
        "PLAY" => "Play",
        "PASS" => "Pass",
        "SELL" => "Sell",
        "PICK" => "Pick",
        "ACTIVATE" => "Activate",
        _ => "Consider",
    };
    Action {
        kind,
        target_entity_id: c.entity_id,
        cost,
        text: format!("{verb} {}", c.name),
        detail: format!("{zone} {}  ·  {cost}g", c.zone_position),
        ..Default::default()
    }
}
pub(crate) fn target(a: &mut Action, c: &Card) {
    a.effect_target_entity_id = c.entity_id;
    a.text += &format!(" → {}", c.name);
    a.detail += &format!(" → board {}", c.zone_position)
}
pub fn fit<'a>(board: &[Card], cat: &'a Catalog) -> Option<(&'a Build, i32)> {
    ranked_builds(board, cat).into_iter().next()
}
pub fn ranked_builds<'a>(board: &[Card], cat: &'a Catalog) -> Vec<(&'a Build, i32)> {
    let names: HashSet<_> = board.iter().map(|c| &c.name).collect();
    let mut matches: Vec<_> = cat
        .builds
        .iter()
        .filter_map(|b| {
            let bodies = board.iter().filter(|c| c.is(&b.tribe)).count() as i32;
            let n = b.engines.iter().filter(|s| names.contains(*s)).count() as i32;
            if bodies < 2 && n == 0 {
                return None;
            }
            let support = b.support.iter().filter(|s| names.contains(*s)).count() as i32;
            let roles = board
                .iter()
                .filter(|c| {
                    cat.roles
                        .get(&c.card_id)
                        .is_some_and(|v| v.contains(&b.tribe))
                })
                .count()
                .min(2) as i32;
            let guide = cat.guides.get(&b.guide).map_or(0, |(_, cards)| {
                cards.iter().filter(|x| names.contains(x)).count().min(3) as i32
            });
            Some((b, 5 * n + bodies.min(4) + support * 2 + guide + roles))
        })
        .collect();
    matches.reverse();
    matches.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    matches
}
pub fn synergy(c: &Card, b: &Build) -> i32 {
    if b.engines.contains(&c.name) {
        5
    } else if b.support.contains(&c.name) {
        3
    } else if c.is(&b.tribe) {
        1
    } else {
        0
    }
}
pub fn value(c: &Card, board: &[Card], cat: &Catalog) -> f64 {
    let stats = ((c.attack.max(0) + 1) as f64 * (c.health.max(0) + 1) as f64).sqrt();
    let mut v = stats * 0.8 + c.tier as f64 * 0.7 + if c.golden { 5. } else { 0. };
    if !c.after_opening
        && c.name == "Fire-forged Evoker"
        && let Some((a, h)) = c.script_stats
    {
        // Count the stats granted to the actual board, not the printed body alone.
        v += 0.4 * (a + h) as f64 * board.iter().filter(|t| t.is("DRAGON")).count() as f64;
    }
    if c.divine_shield {
        v += stats * 0.4 + 1.5
    }
    if c.reborn {
        v += 2.2
    }
    if c.windfury {
        v += stats * 0.18
    }
    if c.venomous || c.poisonous {
        v += 9.
    }
    if let Some(d) = cat.description(c) {
        let text = d.text.to_lowercase();
        for k in [
            "battlecry",
            "deathrattle",
            "rally:",
            "avenge",
            "end of your turn",
            "give",
            "discover",
            "summon",
            "gold",
            "refresh",
            "permanent",
            "blood gem",
            "whenever",
        ] {
            if text.contains(k) {
                v += 0.85
            }
        }
        for other in board {
            if other.entity_id == c.entity_id {
                continue;
            }
            for t in &other.tribes {
                let word = match t.as_str() {
                    "MECHANICAL" => "mech".into(),
                    _ => t.to_lowercase(),
                };
                if text.contains(&word) {
                    v += 1.1
                }
                if c.is(t) {
                    v += 0.48
                }
            }
        }
    }
    v
}
pub struct Offer<'a> {
    pub card: &'a Card,
    pub reason: String,
    score: f64,
}
impl<'a> Offer<'a> {
    pub(crate) fn new(card: &'a Card, reason: String, score: f64) -> Self {
        Self {
            card,
            reason,
            score,
        }
    }
}
pub fn ranked_offers<'a>(s: &'a State, cat: &Catalog) -> Vec<Offer<'a>> {
    if s.alternate {
        return crate::timewarp::ranked(s, cat);
    }
    let build = fit(&s.board, cat).map(|x| x.0);
    let urgent = s.hp() > 0 && (s.hp() <= 15 || s.hp() <= s.damage_cap);
    let mut ranked = vec![];
    for c in &s.choices {
        let paid = c.card_type == "BATTLEGROUND_TRINKET";
        if paid && c.cost > s.gold {
            continue;
        }
        let mut score = value(c, &s.board, cat);
        let mut reasons = vec![];
        if c.card_type == "HERO" {
            if let Some((avg, n)) = cat.hero_stats(c, &s.mode) {
                score += (if s.mode == "duos" {
                    (2.5 - avg) * 16.
                } else {
                    (4.5 - avg) * 8.
                }) * n as f64
                    / (n + 100) as f64;
                reasons.push(format!("{avg:.2} avg · {n} games"));
            }
        } else if c.minion() {
            let copies = s.copies(c);
            if copies >= 2 {
                score += 18.;
                reasons.push("Completes a triple".into());
            } else if copies == 1 {
                score += 3.;
                reasons.push("Makes a pair".into());
            }
            if s.mode == "duos"
                && c.ally_triple
                && !c.golden
                && s.gold > if paid { c.cost } else { 0 }
            {
                score += if urgent { 3. } else { 8. };
                reasons.push("Partner triple if passable".into());
            }
            if let Some(b) = build {
                let fit = synergy(c, b);
                score += fit as f64;
                if fit >= 3 {
                    reasons.push(format!(
                        "{} {}",
                        b.name,
                        if fit == 5 { "core" } else { "support" }
                    ));
                }
            }
            if copies < 2 && s.board.len() == 7 {
                let weakest = s
                    .board
                    .iter()
                    .filter(|v| sale_guard(s, v, build).is_none())
                    .map(|v| value(v, &s.board, cat))
                    .min_by(f64::total_cmp);
                let impact = weakest.map(|n| value(c, &s.board, cat) - n);
                if impact.is_none_or(|n| n <= 0.) {
                    score *= if urgent { 0.45 } else { 0.75 };
                    reasons.push(
                        if weakest.is_some() {
                            "Limited immediate upgrade"
                        } else {
                            "No unprotected slot"
                        }
                        .into(),
                    );
                }
            }
            if urgent
                && (c.divine_shield
                    || c.venomous
                    || c.poisonous
                    || c.reborn
                    || c.name == "Leeroy the Reckless")
            {
                score += 3.;
                reasons.push("Immediate combat keyword".into());
            }
            if reasons.is_empty() {
                reasons.push(format!("{} · Tier {}", c.stats(), c.tier));
            }
        } else if matches!(c.card_type.as_str(), "SPELL" | "BATTLEGROUND_SPELL") {
            let mut base = Line {
                state: s.clone(),
                actions: vec![],
                bonus: 0.,
                score: 0.,
                stop: false,
            };
            base.evaluate(cat);
            let mut best = None;
            for e in effects(c, cat) {
                let targets = if e.target { s.board.len() } else { 1 };
                for i in 0..targets {
                    if let Some(mut line) = spell(cat, &base, c, &e, e.target.then_some(i)) {
                        line.evaluate(cat);
                        let gain = line.score - base.score;
                        if best.as_ref().is_none_or(|(x, _)| gain > *x) {
                            let reason = if e.target {
                                format!("Try on {}", s.board[i].name)
                            } else if e.kind == "BOARD_BUFF" {
                                format!("Buffs {} minions", s.board.len())
                            } else if e.kind == "GAIN_GOLD" {
                                format!("+{}g now", e.amount)
                            } else if e.kind == "REPLAN" {
                                "Recheck after reveal".into()
                            } else {
                                "Playable on this board".into()
                            };
                            best = Some((gain, reason));
                        }
                    }
                }
            }
            if let Some((gain, reason)) = best {
                score += gain.clamp(-10., 30.);
                reasons.push(reason);
            } else if !effects(c, cat).is_empty() {
                score -= 4.;
                reasons.push("No modeled play now".into());
            }
        }
        if c.card_type != "HERO"
            && s.mode == "solo"
            && let Some(avg) = cat.warps.get(&c.card_id)
        {
            score += (4.06 - avg).clamp(-2., 2.);
        }
        if paid {
            score -= c.cost as f64 * 0.7;
            reasons.push(format!("{}g left", s.gold - c.cost));
        }
        ranked.push(Offer {
            card: c,
            reason: reasons.join(" · "),
            score,
        });
    }
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    ranked
}
pub fn offers<'a>(s: &'a State, cat: &Catalog) -> Vec<&'a Card> {
    ranked_offers(s, cat).into_iter().map(|o| o.card).collect()
}

pub fn effects(c: &Card, cat: &Catalog) -> Vec<Effect> {
    if !c.safe_to_play() {
        return vec![];
    }
    if let Some(es) = cat.effects.get(&c.card_id) {
        return es.clone();
    }
    let Some(d) = cat.description(c) else {
        return vec![];
    };
    if !matches!(c.card_type.as_str(), "SPELL" | "BATTLEGROUND_SPELL") {
        return vec![];
    }
    let t = &d.text;
    let nums: Vec<i32> = t
        .split(|x: char| !x.is_ascii_digit())
        .filter_map(|s| s.parse().ok())
        .collect();
    let mut e = Effect::default();
    if t.starts_with("Discover ") || t.starts_with("Get a random") {
        e.kind = "REPLAN".into();
        e.amount = 8
    } else if t.starts_with("Gain ") && t.contains("Gold") && !t.contains("next") {
        e.kind = "GAIN_GOLD".into();
        e.amount = nums.first().copied().unwrap_or(1)
    } else if nums.len() >= 2
        && (t.starts_with("Give your minions +")
            || t.starts_with("Give a minion +")
            || t.starts_with("Set a minion's stats to "))
    {
        e.target = !t.starts_with("Give your");
        e.kind = if !e.target {
            "BOARD_BUFF"
        } else if t.starts_with("Set") {
            "TARGET_SET_STATS"
        } else {
            "TARGET_BUFF"
        }
        .into();
        e.attack = nums[0];
        e.health = nums[1]
    } else {
        return vec![];
    }
    vec![e]
}
/// The weakest replaceable body on a full board.
fn bench_floor(s: &State, cat: &Catalog) -> Option<f64> {
    if s.board.len() < 7 {
        return Some(0.);
    }
    let build = fit(&s.board, cat).map(|x| x.0);
    s.board
        .iter()
        .filter(|c| sale_guard(s, c, build).is_none())
        .map(|c| value(c, &s.board, cat))
        .min_by(f64::total_cmp)
}
/// Credit for a minion waiting in hand. On a full board it only counts for what
/// it adds over the body it would replace, unless it is part of a pair.
fn bench(s: &State, c: &Card, floor: Option<f64>, cat: &Catalog) -> f64 {
    let worth = value(c, &s.board, cat);
    if s.copies(c) > 0 {
        return worth * 0.36;
    }
    floor.map_or(0., |f| (worth - f).max(0.)) * 0.36
}
#[derive(Clone)]
struct Line {
    state: State,
    actions: Vec<Action>,
    bonus: f64,
    score: f64,
    stop: bool,
}
impl Line {
    fn next(&self, a: Action) -> Self {
        let mut x = self.clone();
        x.state.gold -= a.cost;
        x.actions.push(a);
        x
    }
    fn evaluate(&mut self, cat: &Catalog) {
        self.state.sync_shredder();
        let s = &self.state;
        let b = &s.board;
        let mut score = b.iter().map(|c| value(c, b, cat)).sum::<f64>();
        if let Some((build, n)) = fit(b, cat)
            && b.iter().any(|c| build.engines.contains(&c.name))
        {
            score += ((n - 5).max(0) as f64 * 1.35).min(13.)
        }
        let floor = bench_floor(s, cat);
        for c in &s.hand {
            if c.restriction() == Some(HandRestriction::Locked) {
                continue;
            }
            score += if c.minion() {
                bench(s, c, floor, cat)
            } else {
                1.
            };
        }
        for c in s.owned().filter(|c| c.minion() && !c.golden) {
            if s.copies(c) > 0 {
                score += 1.4
            }
        }
        // Replace the generic hand credit with expected shielded combat value.
        for (c, weight) in shredder_targets(s) {
            let mut shielded = c.clone();
            shielded.divine_shield = true;
            let battlecry = cat.description(c).is_some_and(|d| d.has("BATTLECRY"));
            let summoned = value(&shielded, b, cat) - if battlecry { 2. } else { 0. };
            score += weight * (summoned - bench(s, c, floor, cat));
        }
        let low = s.hp() <= 15;
        score += s.tavern_tier as f64 * if low { 2.0 } else { 5.2 }
            + s.gold as f64 * 1.05
            + s.free_refreshes as f64 * 1.3;
        if s.tavern_tier >= 2 && s.turn == 2 {
            score += 7.
        }
        let future = routes(s, &self.actions, false)
            .into_iter()
            .map(|v| v.1)
            .fold(0., f64::max);
        self.score = score + self.bonus + future + crate::decision::scaling(s, cat).1
            - self.actions.len() as f64 * 0.05;
    }
}
pub fn forecast(s: &State) -> (String, f64) {
    routes(s, &[], true)
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.2.cmp(&a.2)))
        .map(|(text, score, _)| (text, score))
        .unwrap_or_default()
}
fn routes(s: &State, actions: &[Action], render: bool) -> Vec<(String, f64, i32)> {
    let refund = i32::from(
        s.hero.as_deref() == Some("Trade Prince Gallywix")
            && actions.iter().any(|a| a.kind == "SELL"),
    );

    let low = s.hp() <= 15;
    let mut options = Vec::with_capacity(3);
    'candidate: for level in 0..=2 {
        let mut tier = s.tavern_tier;
        let mut size = s.board.len() as i32;
        let mut score = 0.;
        let mut steps = String::new();
        for step in 1..=2 {
            let turn = s.turn + step;
            let mut gold = (turn + 2).min(10)
                + s.income_bonus[(step - 1) as usize]
                + if step == 1 { refund } else { 0 };
            let buy = if s.hero.as_deref() == Some("Millhouse Manastorm") {
                2
            } else {
                3
            };

            if step == level {
                let cost = s.tavern_upgrade_cost.map_or(100, |n| (n - step).max(0));
                if tier >= 6 || cost > gold || low && cost > gold - 4 {
                    continue 'candidate;
                }
                gold -= cost;
                if s.hero.as_deref() == Some("Forest Warden Omu") {
                    gold += 2
                }
                tier += 1;
            }
            let fill = (7 - size).max(0).min(gold / buy);
            size += fill;
            score += (fill as f64 * 3.5
                + (gold / buy - fill) as f64
                + tier as f64 * if size >= 5 && !low { 2. } else { 0.7 })
                * if step == 1 { 1. } else { 0.7 };
            if render {
                use std::fmt::Write;
                if step == 2 {
                    steps.push_str(" → ");
                }
                let _ = write!(steps, "T{turn} ");
                if step == level {
                    let _ = write!(steps, "Tier {tier} · {gold}g left");
                } else {
                    let _ = write!(steps, "{gold}g");
                }
                let buys = gold / buy;
                if fill > 0 {
                    let _ = write!(steps, " · fill {fill}");
                } else if buys > 0 {
                    let _ = write!(
                        steps,
                        " · up to {buys} buy{}",
                        if buys == 1 { "" } else { "s" }
                    );
                }
            }
        }
        options.push((steps, score * if low { 0.13 } else { 0.38 }, level));
    }
    options
}
/// Use the actual planned minion plays and sales, leaving unknown reveals unresolved.
pub fn planned_routes(s: &State, plan: &[Action]) -> Vec<(String, String)> {
    projected_routes(s, plan, &Catalog::default())
}
pub fn projected_routes(s: &State, plan: &[Action], cat: &Catalog) -> Vec<(String, String)> {
    let mut next = s.clone();
    for a in plan {
        for (bonus, gain) in next.income_bonus.iter_mut().zip(a.income) {
            *bonus += gain;
        }
        match a.kind {
            "LEVEL" => {
                next.tavern_tier += 1;
                next.tavern_upgrade_cost = None;
            }
            "SELL" => next.board.retain(|x| x.entity_id != a.target_entity_id),
            "PLAY" => {
                if let Some(c) = s.get(a.target_entity_id).filter(|c| c.minion()) {
                    next.board.push(c.clone());
                }
            }
            _ => {}
        }
    }
    let (cores, growth) = crate::decision::scaling(&next, cat);
    let mut choices = routes(&next, plan, true);
    choices.sort_by(|a, b| b.1.total_cmp(&a.1));
    choices
        .into_iter()
        .map(|(detail, _, level)| {
            let label = if level == 0 {
                format!("Stay at Tier {}", next.tavern_tier)
            } else {
                format!("Level on T{}", next.turn + level)
            };
            let detail = if growth > 0. {
                format!("{detail} · {cores} engines · +{growth:.1} scaling points over two turns")
            } else {
                detail
            };
            let gain = crate::decision::retained_gain(&next);
            let detail = if gain > 0 {
                format!(
                    "{detail} · if retained buffs repeat +{gain} stats next turn, +{} over two",
                    2 * gain
                )
            } else {
                detail
            };
            (label, detail)
        })
        .collect()
}

/// Split credit among equal-health candidates instead of assuming a particular tie break.
pub fn shredder_targets(s: &State) -> Vec<(&Card, f64)> {
    let slots = s
        .board
        .iter()
        .filter(|c| c.shredder())
        .map(|c| if c.golden { 2 } else { 1 })
        .max()
        .unwrap_or(0);
    if slots == 0 {
        return vec![];
    }
    let mut hand = s
        .hand
        .iter()
        .filter(|c| c.unlocked_minion())
        .collect::<Vec<_>>();
    hand.sort_by_key(|c| std::cmp::Reverse(c.health));
    let mut out = vec![];
    let mut left = slots;
    for tied in hand.chunk_by(|a, b| a.health == b.health) {
        let n = left.min(tied.len());
        out.extend(tied.iter().map(|c| (*c, n as f64 / tied.len() as f64)));
        left -= n;
        if left == 0 {
            break;
        }
    }
    out
}
fn hold_hint(s: &State) -> Option<String> {
    let targets = shredder_targets(s);
    if targets.is_empty() {
        return None;
    }
    if targets.iter().any(|(_, w)| *w < 1.) {
        return Some("Shredder · tied Health, summon uncertain".into());
    }
    let names = targets
        .iter()
        .map(|(c, _)| c.name.as_str())
        .collect::<Vec<_>>()
        .join(" and ");
    Some(format!(
        "Hold {names} for Shredder · Divine Shield on summon"
    ))
}

// Compare a random recruit with buying a known body on the same scale.
// Stop at the reveal. Never pick an outcome in the recorded action sequence.
fn recruit_reveal(s: &State, id: &str, cat: &Catalog) -> Option<(f64, String)> {
    let outcome = |c: &Card| {
        let v = value(c, &s.board, cat);
        let mut worth = if s.board.len() < 7 { v } else { v * 0.36 };
        if s.board.iter().any(Card::shredder) && s.hand.iter().all(|v| !v.unlocked_minion()) {
            let mut shielded = c.clone();
            shielded.divine_shield = true;
            let penalty = if cat.description(c).is_some_and(|d| d.has("BATTLECRY")) {
                2.
            } else {
                0.
            };
            worth = worth.max(value(&shielded, &s.board, cat) - penalty);
        }
        worth
    };
    let lasso = id == "BG28_512";
    let mut values = if lasso {
        s.shop
            .iter()
            .filter(|c| c.minion())
            .map(outcome)
            .collect::<Vec<_>>()
    } else {
        cat.cards
            .values()
            .filter(|d| {
                d.is_pool_minion
                    && d.tier == 1
                    && (s.available_tribes.is_empty()
                        || d.tribes.is_empty()
                        || d.tribes
                            .iter()
                            .any(|t| t == "ALL" || s.available_tribes.contains(t)))
            })
            .map(|d| {
                outcome(&Card {
                    card_id: d.card_id.clone(),
                    name: d.name.clone(),
                    tier: 1,
                    card_type: "MINION".into(),
                    attack: d.attack,
                    health: d.health,
                    tribes: d.tribes.clone(),
                    divine_shield: d.has("DIVINE_SHIELD"),
                    reborn: d.has("REBORN"),
                    windfury: d.has("WINDFURY"),
                    ..Default::default()
                })
            })
            .collect()
    };
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len() as f64;
    let mut expected = values.iter().sum::<f64>() / n;
    let mut detail = if lasso {
        format!("Random pick from {} shop minions", values.len())
    } else {
        "Random Tier 1 minion".into()
    };
    if id == "BG33_101" {
        // Best of three equally likely independent offers.
        expected = values
            .iter()
            .enumerate()
            .map(|(i, v)| v * (((i + 1) as f64 / n).powi(3) - (i as f64 / n).powi(3)))
            .sum();
        detail = "Estimated Tier 1 Discover".into();
    }
    if s.turn == 1
        && s.gold == 1
        && !s.shop.iter().any(|c| c.cost == 1)
        && !s
            .hero_power
            .as_ref()
            .is_some_and(|p| !s.hero_power_used && p.cost == 1)
    {
        expected -= 1.05;
        detail += " · 1g left without a purchase";
    }
    Some((expected, detail))
}
fn spell(cat: &Catalog, line: &Line, c: &Card, e: &Effect, index: Option<usize>) -> Option<Line> {
    let mut a = action("PLAY", c, 0);
    if let Some(i) = index {
        target(&mut a, &line.state.board[i])
    }
    if let Some(label) = &e.choice {
        a.detail += &format!(" · {label}")
    }
    let mut x = line.next(a);
    let s = &mut x.state;
    s.hand.retain(|v| v.entity_id != c.entity_id);
    let code = e.code.as_deref().unwrap_or("");
    let mut buff = (e.attack, e.health);
    if let Some(i) = index {
        let t = &s.board[i];
        let legal = match code {
            "corrupted_cupcakes" | "methodical_madness" => {
                t.is("DEMON") && s.shop.iter().any(Card::minion)
            }
            "arcane_absorption" => t.is("ELEMENTAL") && s.shop.iter().any(Card::minion),
            "eyes_earth_mother" => !t.golden && (1..=4).contains(&t.tier),
            "chefs_choice" | "lost_staff_hamuul" | "eonar_favor" => {
                t.tribes.iter().any(|k| k != "INVALID")
            }
            "channel_devourer" => s.board.len() >= 2 && !t.golden,
            "robust_evolution" => !t.golden && t.tier < 7,
            _ => true,
        };
        if !legal || (!c.targets.is_empty() && !c.targets.contains(&t.entity_id)) {
            return None;
        }
        if e.kind == "REPLAN" {
            let power = ((t.attack + t.health).max(0) as f64).sqrt();
            x.bonus += match code {
                "channel_devourer" | "robust_evolution" => -0.55 * power,
                "arcane_absorption" => {
                    s.shop
                        .iter()
                        .filter(|c| c.minion())
                        .map(|c| c.health)
                        .max()
                        .unwrap_or(0) as f64
                        * 0.25
                }
                "eyes_earth_mother" => t.tier as f64 + power * 0.3,
                _ => power * 0.15,
            }
        }
    }
    if code == "blood_gem" {
        buff = s.gems;
        x.actions.last_mut()?.detail += &format!(" · +{}/+{}", buff.0, buff.1);
    }
    match e.kind.as_str() {
        "GAIN_GOLD" => s.gold += e.amount,
        "FREE_REFRESHES" => s.free_refreshes += e.amount,
        "SET_ARMOR" => {
            if s.armor >= e.amount {
                return None;
            }
            x.bonus += (e.amount - s.armor) as f64 * 0.6;
            s.armor = e.amount
        }
        "REPLAN" => {
            if c.card_id == "BG28_512"
                || (s.turn == 1 && matches!(c.card_id.as_str(), "BG28_504" | "BG33_101"))
            {
                let (expected, detail) = recruit_reveal(s, &c.card_id, cat)?;
                x.bonus += expected;
                for a in x
                    .actions
                    .iter_mut()
                    .filter(|a| a.target_entity_id == c.entity_id)
                {
                    a.detail = if a.kind == "BUY" {
                        format!("Shop {} · {}g · {detail}", c.zone_position, a.cost)
                    } else {
                        format!("{detail} · recheck after reveal")
                    };
                }
            } else {
                x.bonus += e.amount.max(5) as f64;
            }
            x.stop = true
        }
        "SHOP_BUFF" => {
            if !s.shop.iter().any(Card::minion) {
                return None;
            }
            x.bonus += 2.5;
            for v in &mut s.shop {
                if v.minion() {
                    v.attack += buff.0;
                    v.health += buff.1
                }
            }
        }
        "BOARD_BUFF" => {
            x.actions.last_mut()?.detail +=
                &format!(" · +{}/+{} to {} minions", buff.0, buff.1, s.board.len());
            if s.board.is_empty() {
                return None;
            }
            for v in &mut s.board {
                v.attack += buff.0;
                v.health += buff.1
            }
        }
        _ if index.is_some() => {
            let i = index?;
            let v = &mut s.board[i];
            if !c.targets.is_empty() && !c.targets.contains(&v.entity_id) {
                return None;
            }
            match (e.kind.as_str(), code) {
                ("TARGET_SET_STATS", _) => {
                    v.attack = buff.0;
                    v.health = buff.1
                }
                ("TARGET_DIVINE_SHIELD", _) => {
                    if v.divine_shield {
                        return None;
                    }
                    v.divine_shield = true
                }
                (_, "tricky_trousers") => {
                    v.attack += 1;
                    v.health += 2;
                    v.taunt = !v.taunt
                }
                (_, "deepwater_clan") => {
                    v.attack += 2;
                    v.health += 2;
                    for t in &mut s.board {
                        if t.is("MURLOC") {
                            t.attack += 2;
                            t.health += 2
                        }
                    }
                }
                (_, "shifting_tide") => {
                    let n = if v.is("NAGA") { 4 } else { 2 };
                    v.attack += n;
                    v.health += n
                }
                (_, "eonar_favor") => {
                    for t in &mut s.shop {
                        if v.tribes.iter().any(|k| t.is(k)) {
                            t.attack += 3;
                            t.health += 3
                        }
                    }
                    x.bonus += 2.
                }
                (_, "winners_bread") => {
                    v.attack += 2;
                    v.health += 3;
                    x.bonus += 1.5
                }
                (_, "eyes_earth_mother") => {
                    if v.golden || v.tier > 4 {
                        return None;
                    }
                    v.golden = true;
                    x.bonus += 4.;
                    x.stop = true
                }
                (_, "natural_blessing") => {
                    let tribes = v.tribes.clone();
                    if tribes.is_empty() {
                        return None;
                    }
                    for t in &mut s.board {
                        if tribes.iter().any(|q| t.is(q)) {
                            t.attack += buff.0;
                            t.health += buff.1
                        }
                    }
                }
                ("TARGET_BUFF", _) => {
                    v.attack += buff.0;
                    v.health += buff.1;
                    v.taunt |= e.taunt;
                    if v.is("ELEMENTAL") {
                        match e.keyword.as_deref() {
                            Some("Divine Shield") => v.divine_shield = true,
                            Some("Windfury") => v.windfury = true,
                            Some("Reborn") => v.reborn = true,
                            Some("Taunt") => v.taunt = true,
                            _ => {}
                        }
                    }
                }
                _ => return None,
            }
        }
        _ => match code {
            "wave_of_gold" | "sanctify" | "goldrinn_blessing" => {
                for v in &mut s.board {
                    if code == "sanctify" && !v.divine_shield
                        || code == "goldrinn_blessing" && !v.is("BEAST")
                    {
                        continue;
                    }
                    let n = if v.golden && code == "wave_of_gold" {
                        2
                    } else {
                        1
                    };
                    v.attack += buff.0 * n;
                    v.health += buff.1 * n
                }
            }
            "queens_command" => {
                for t in &mut s.board {
                    let n = if t.is("NAGA") { 4 } else { 2 };
                    t.attack += n;
                    t.health += n
                }
            }
            "menagerie_tableware" => {
                let types: HashSet<_> = s.board.iter().flat_map(|c| c.tribes.iter()).collect();
                if types.iter().any(|t| t.as_str() == "ALL") {
                    return None;
                }
                let amount = 3 * (1 + types.len() as i32);
                for c in &mut s.board {
                    c.attack += amount;
                    c.health += amount
                }
            }
            "healthy_bounty" | "hostile_bounty" | "might_stormwind" => {
                let (a, h) = match code {
                    "healthy_bounty" => (0, 4),
                    "hostile_bounty" => (4, 0),
                    _ => (1, 2),
                };
                if s.board.len() > 4 {
                    x.bonus += 6.;
                    x.stop = true
                } else {
                    for t in &mut s.board {
                        t.attack += a;
                        t.health += h
                    }
                }
            }
            "selfish_bounty" => {
                let t = s.board.first_mut()?;
                t.attack += 6;
                t.health += 6
            }
            "investment" | "strike_oil" => {
                let oil = code == "strike_oil";
                let a = x.actions.last_mut()?;
                a.income = if oil { [1, 1] } else { [2, 0] };
                for (bonus, gain) in s.income_bonus.iter_mut().zip(a.income) {
                    *bonus += gain;
                }
                a.detail += if oil {
                    " · +1 maximum gold on future turns"
                } else {
                    " · +2g next turn only"
                };
                x.bonus += if oil && s.hp() > 15 { 2.5 } else { 1.1 };
            }
            "overconfidence" | "winds" => {
                x.bonus += e.amount as f64 * if s.hp() <= 15 { 0.25 } else { 1. };
                x.stop = true
            }
            _ => return None,
        },
    }
    if code == "blood_gem"
        && let Some(i) = index
        && s.board[i].name == "Geomagus Roogug"
        && s.board.len() > 1
    {
        let n = if s.board[i].golden { 2 } else { 1 };
        if s.board.len() == 2 && s.board[1 - i].name != "Geomagus Roogug" {
            let other = &mut s.board[1 - i];
            other.attack += n * buff.0;
            other.health += n * buff.1;
            x.actions.last_mut()?.detail += &format!(" · Also buffs {}", other.name);
        } else {
            x.bonus += f64::from(n) * (buff.0 + buff.1) as f64 * 0.35;
            x.actions.last_mut()?.detail += " · Recheck after random Gem target";
            x.stop = true;
        }
    }
    Some(x)
}

#[derive(Default)]
pub struct Partner<'a> {
    pub seen: Option<&'a crate::log::Seen>,
    pub build: Option<&'a Build>,
    pub rival: Option<&'a crate::log::Seen>,
    pub live: Option<&'a crate::link::Live>,
}
impl<'a> Partner<'a> {
    pub fn new(
        s: &State,
        cat: &'a Catalog,
        seen: Option<&'a crate::log::Seen>,
        manual: Option<usize>,
    ) -> Self {
        if s.mode != "duos" {
            return Self::default();
        }
        let seen = seen.filter(|a| (1..=2).contains(&(s.turn - a.turn)));
        let build = manual.and_then(|i| cat.builds.get(i)).or_else(|| {
            let board = &seen?.board;
            fit(board, cat)
                .filter(|(b, _)| board.iter().any(|c| synergy(c, b) >= 3))
                .map(|x| x.0)
        });
        Self {
            seen,
            build,
            rival: None,
            live: None,
        }
    }
    /// Use a partner's own snapshot. A manual build choice still wins.
    pub fn with_live(
        mut self,
        cat: &'a Catalog,
        live: Option<&'a crate::link::Live>,
        manual: Option<usize>,
    ) -> Self {
        self.live = live;
        if manual.is_none()
            && let Some(b) = live.and_then(|l| cat.builds.get(l.build?))
        {
            self.build = Some(b);
        }
        self
    }
    fn offer(&self, line: &Line, c: &Card, cat: &Catalog) -> Option<Line> {
        let s = &line.state;
        if s.mode != "duos"
            || s.gold < 1
            || c.golden
            || !c.minion()
            || s.copies(c) > 0
            || line.actions.iter().any(|a| a.kind == "PASS")
            || fit(&s.board, cat).is_some_and(|(b, _)| synergy(c, b) == 5)
            || self.live.is_some_and(|l| l.hand.len() >= 10)
        {
            return None;
        }
        let bought = line
            .actions
            .iter()
            .any(|a| a.kind == "BUY" && a.target_entity_id == c.entity_id);
        if !bought && !c.passable {
            return None;
        }
        let copies = self.live.map_or_else(
            || {
                self.seen.map_or(0, |a| {
                    a.board
                        .iter()
                        .filter(|x| !x.golden && x.name == c.name)
                        .count()
                })
            },
            |l| l.copies(&c.name),
        );
        let core = self.build.is_some_and(|b| synergy(c, b) == 5);
        let (reason, benefit) = if c.ally_triple || copies >= 2 {
            (
                if self.live.is_some() {
                    "partner triple"
                } else {
                    "possible partner triple"
                },
                15.,
            )
        } else if core && (s.hp() > 15 || !bought) {
            ("partner engine", 10.)
        } else if (c.ally_pair || copies == 1) && self.build.is_some_and(|b| synergy(c, b) >= 3) {
            ("partner pair", 6.)
        } else {
            return None;
        };
        let mut a = action("PASS", c, 1);
        a.detail = format!("Hand {} · 1g · {reason}", c.zone_position);
        let mut x = line.next(a);
        if let Some(buy) = x
            .actions
            .iter_mut()
            .find(|a| a.kind == "BUY" && a.target_entity_id == c.entity_id)
        {
            buy.detail = format!(
                "Shop {} · {}g including pass · {reason} · check portal",
                c.zone_position,
                buy.cost + 1
            );
        }
        x.state.hand.retain(|v| v.entity_id != c.entity_id);
        let age = self.seen.map_or(0, |a| s.turn - a.turn - 1);
        x.bonus += benefit - 2. * age as f64;
        Some(x)
    }
}
pub fn sale_guard(s: &State, c: &Card, build: Option<&Build>) -> Option<&'static str> {
    if c.shredder() {
        Some("Hand summon")
    } else if c.golden {
        Some("Golden")
    } else if build.is_some_and(|b| b.engines.contains(&c.name)) {
        Some("Build engine")
    } else if s.copies(c) > 0 {
        Some("Pair")
    } else if c.venomous || c.poisonous || c.name == "Leeroy the Reckless" {
        Some("Lethal trade")
    } else {
        None
    }
}
/// Points for an upgrade when a whole Tier behind the usual pace.
///
/// The Gold alone makes an upgrade look worse than nearly any minion, because the
/// score sees this turn and not the shops that follow. In 300 simulated games this
/// beat the planner without it (average place 2.41, even is 2.50). Anything from
/// 6 to 14 comes about equally close to the upgrades in recorded games.
const CATCH_UP: f64 = 10.;

fn expand(
    line: &Line,
    cat: &Catalog,
    partner: &Partner,
    strategy: &crate::strategy::Strategy,
    out: &mut Vec<Line>,
) {
    let s = &line.state;
    let replacing = line.actions.last().is_some_and(|a| a.kind == "SELL");
    if !replacing && s.hand.len() < 10 {
        for c in s.shop.iter().filter(|c| c.cost <= s.gold) {
            if !c.minion() && effects(c, cat).is_empty() {
                continue;
            }
            let mut a = action("BUY", c, c.cost);
            let copies = s.copies(c);
            if copies >= 2 {
                a.detail += " · Completes a triple"
            } else if copies == 1 {
                a.detail += " · Makes a pair"
            } else if let Some(d) = cat.description(c)
                && !d.text.is_empty()
            {
                a.detail += &format!(" · {}", brief(&d.text, 85))
            }
            let mut x = line.next(a);
            if let Some((sample, weight)) = cat.turns.purchase(s, c)
                && weight != 0.
            {
                x.bonus += weight;
                x.actions.last_mut().unwrap().detail +=
                    &format!(" · Firestone T{} {}", s.turn, sample.label());
            }
            x.state.shop.retain(|v| v.entity_id != c.entity_id);
            x.state.hand.push(c.clone());
            if copies >= 2 {
                x.stop = true;
                x.bonus += 20.
            }
            out.push(x)
        }
    }
    for c in &s.hand {
        if !c.safe_to_play() {
            continue;
        }
        if c.minion() {
            if !replacing && let Some(mut x) = partner.offer(line, c, cat) {
                x.bonus += strategy.pass_bonus();
                out.push(x)
            }
            if s.board.len() == 7 {
                continue;
            }
            let mut a = action("PLAY", c, 0);
            if !c.targets.is_empty()
                && let Some(t) = s
                    .board
                    .iter()
                    .filter(|v| c.targets.contains(&v.entity_id))
                    .max_by_key(|v| v.attack + v.health)
                && matches!(
                    c.card_id.trim_end_matches("_G"),
                    "BG25_034" | "BG31_300" | "BG27_084"
                )
            {
                target(&mut a, t)
            }
            let mut x = line.next(a);
            x.state.hand.retain(|v| v.entity_id != c.entity_id);
            x.state.board.push(c.clone());
            if replacing {
                x.actions.last_mut().unwrap().detail =
                    format!("Fill the open slot · {}", c.stats());
                let sale = x.actions.len() - 2;
                x.actions[sale].detail += &format!(" · Replace with {} ({})", c.name, c.stats());
            }
            if let Some((id, build, _)) = &strategy.pivot
                && *id == c.entity_id
            {
                x.bonus += 2.5;
                x.actions.last_mut().unwrap().detail += &format!(" · Pivot option · {build}");
            }
            if cat
                .description(c)
                .is_some_and(|d| d.has("BATTLECRY") || d.text.contains("Discover"))
            {
                x.stop = true
            }
            out.push(x)
        } else if !replacing {
            for e in effects(c, cat) {
                if e.target {
                    for i in 0..s.board.len() {
                        if let Some(x) = spell(cat, line, c, &e, Some(i)) {
                            out.push(x)
                        }
                    }
                } else if let Some(x) = spell(cat, line, c, &e, None) {
                    out.push(x)
                }
            }
        }
    }
    if replacing {
        return;
    }
    if let Some(price) = s
        .tavern_upgrade_cost
        .filter(|p| *p >= 0 && *p <= s.gold && s.tavern_tier < 7)
    {
        let mut x = line.next(Action {
            kind: "LEVEL",
            cost: price,
            text: format!("Upgrade to Tier {}", s.tavern_tier + 1),
            detail: format!("Spend {price}g · {}g remaining", s.gold - price),
            ..Default::default()
        });
        if s.hero.as_deref() == Some("Forest Warden Omu") {
            x.state.gold += 2;
            x.actions.last_mut().unwrap().detail = format!(
                "Spend {price}g · Everbloom returns 2g · {}g left",
                x.state.gold
            );
        }
        if let Some(ally) = partner.seen
            && ally.tier > 0
        {
            if ally.tier > s.tavern_tier && s.hp() <= 15 {
                x.bonus -= 2.
            } else if ally.tier < s.tavern_tier && ally.board.len() >= 6 && s.hp() > 15 {
                x.bonus += 1.5
            }
        }
        x.bonus += strategy.level_bonus(x.state.gold);
        // Turn two has a bonus of its own.
        let behind = crate::pace::tiers_behind(s, cat);
        if s.turn > 2 && behind > 0. {
            x.bonus += CATCH_UP * behind.min(1.);
            if behind >= 0.5
                && let Some(usual) = crate::pace::usual_tier(s.turn, cat)
            {
                x.actions.last_mut().unwrap().detail +=
                    &format!(" · usual pace on turn {}: Tier {usual:.1}", s.turn)
            }
        }
        x.state.tavern_tier += 1;
        x.state.tavern_upgrade_cost = None;
        out.push(x)
    }
    // A sale may fund a specific immediate upgrade. Keep all three actions
    // atomic so a beam cutoff can never recommend an unpaired sale.
    if s.hand.len() < 10 && !line.actions.iter().any(|a| a.kind == "SELL") {
        let build = fit(&s.board, cat).map(|x| x.0);
        let cheapest = s
            .board
            .iter()
            .filter(|c| {
                sale_guard(s, c, build).is_none()
                    && !line
                        .actions
                        .iter()
                        .any(|a| a.target_entity_id == c.entity_id)
            })
            .min_by(|a, b| value(a, &s.board, cat).total_cmp(&value(b, &s.board, cat)));
        if let Some(old) = cheapest {
            for card in s.shop.iter().filter(|c| {
                c.minion()
                    && c.cost == s.gold + 1
                    && c.cost < 100
                    && s.copies(c) < 2
                    && value(c, &s.board, cat) > value(old, &s.board, cat) + 2.
            }) {
                let mut sell = action("SELL", old, -1);
                sell.detail = format!("+1g to buy and play {} for {}g", card.name, card.cost);
                let mut x = line.next(sell);
                x.state.board.retain(|c| c.entity_id != old.entity_id);
                x.state.shop.retain(|c| c.entity_id != card.entity_id);
                x.state.gold -= card.cost;
                x.state.board.push(card.clone());
                x.actions.push(action("BUY", card, card.cost));
                let mut play = action("PLAY", card, 0);
                play.detail = "Fill the open slot".into();
                x.actions.push(play);
                x.stop = true;
                out.push(x)
            }
        }
    }
    if s.board.len() == 7
        && s.hand.iter().any(|c| c.minion() && c.safe_to_play())
        && !line.actions.iter().any(|a| a.kind == "SELL")
    {
        let build = fit(&s.board, cat).map(|r| r.0);
        for c in &s.board {
            if sale_guard(s, c, build).is_some() {
                continue;
            }
            if line
                .actions
                .iter()
                .any(|a| a.target_entity_id == c.entity_id)
            {
                continue;
            }
            let mut a = action("SELL", c, -1);
            a.detail = format!("Board {} · {} · +1g", c.zone_position, c.stats());
            let mut x = line.next(a);
            if s.hero.as_deref() == Some("Trade Prince Gallywix") {
                x.bonus += 0.7;
                x.actions.last_mut().unwrap().detail += " · +1g next turn";
            }
            x.state.board.retain(|v| v.entity_id != c.entity_id);
            out.push(x)
        }
    }
}
fn search(
    s: &State,
    personal: Option<&crate::coach::Model>,
    cat: &Catalog,
    seen: Option<&crate::log::Seen>,
    partner: &Partner,
    alternatives: &mut Vec<Action>,
) -> Vec<Action> {
    let strategy = crate::strategy::Strategy::new(s, cat, partner);
    let mut base = Line {
        state: s.clone(),
        actions: vec![],
        score: 0.,
        bonus: 0.,
        stop: false,
    };
    base.evaluate(cat);
    let mut beam = vec![base.clone()];
    let mut best = std::collections::BTreeMap::new();
    let (depth, width) = if s.gold >= 8 || s.hand.len() >= 3 {
        (7, 18)
    } else if s.gold <= 2 && s.hand.is_empty() {
        (3, 10)
    } else {
        (5, 12)
    };
    for _ in 0..depth {
        let mut next = vec![];
        for line in &beam {
            if !line.stop {
                expand(line, cat, partner, &strategy, &mut next)
            }
        }
        for x in &mut next {
            x.evaluate(cat)
        }
        next.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut unique = HashSet::new();
        next.retain(|x| {
            if x.actions.last().unwrap().kind != "SELL" {
                let a = &x.actions[0];
                let entry = best
                    .entry((a.kind, a.target_entity_id, a.effect_target_entity_id))
                    .or_insert_with(|| x.clone());
                if entry.score < x.score {
                    *entry = x.clone()
                }
            }
            let st = &x.state;
            unique.insert((
                st.gold,
                st.free_refreshes,
                st.income_bonus,
                st.shop
                    .iter()
                    .map(|c| (c.entity_id, c.attack, c.health, c.cost))
                    .collect::<Vec<_>>(),
                st.tavern_tier,
                st.hand.iter().map(|c| c.entity_id).collect::<Vec<_>>(),
                st.board
                    .iter()
                    .map(|c| (c.entity_id, c.attack, c.health, c.divine_shield, c.golden))
                    .collect::<Vec<_>>(),
            ))
        });
        next.retain(|x| !x.stop);
        next.truncate(width);
        if next.is_empty() {
            break;
        }
        beam = next;
    }
    let mut lines: Vec<_> = best.into_values().collect();
    let initial = base.score;
    let build = fit(&s.board, cat).map(|x| x.0);
    let pool = crate::decision::Pool::estimate(s, cat, build, true);
    for line in &mut lines {
        if let Some(level) = line.actions.iter().position(|a| a.kind == "LEVEL") {
            let access = pool.newly_unlocked;
            if let Some(ally) = partner.seen.filter(|a| s.turn - a.turn == 1 && a.tier > 0) {
                if ally.tier >= s.tavern_tier && ally.board.len() < 5 && line.state.gold < 3 {
                    line.score -= 1.5;
                    line.actions[level].detail += " · partner still filling board";
                } else if ally.board.len() >= 6 && ally.tier >= s.tavern_tier && !strategy.urgent {
                    line.score += 0.75;
                    line.actions[level].detail += " · partner has board coverage";
                }
            }
            if access > 0 {
                line.score += access.min(3) as f64 * if strategy.urgent { 0.25 } else { 1.5 };
                line.actions[level].detail += &format!(" · unlocks {access} missing core targets");
            }
            if !strategy.urgent && s.board.len() >= 5 {
                line.score += 1.5;
            }
        }
    }
    let price = refresh_price(s);
    let budget = crate::economy::Budget::new(s);
    let triple = s.shop.iter().any(|c| s.copies(c) >= 2);
    let protected = s
        .shop
        .iter()
        .any(|c| c.minion() && (c.ally_triple || build.is_some_and(|b| synergy(c, b) == 5)));
    if !triple
        && !protected
        && price <= s.gold
        && !s.shop.is_empty()
        && !s.shop.iter().any(|c| c.frozen)
        && s.hand.len() < 10
        && (budget.remaining >= budget.reserve || price == 0)
    {
        let mut a = refresh(s);
        let chance = pool.chance();
        if pool.names > 0 {
            a.detail += &format!(" · ~{:.0}% for a core or triple", chance * 100.);
        }
        let mut x = base.next(a);
        // Terminal expected value. Do not search through an unknown shop.
        let option = if budget.remaining >= budget.reserve {
            1.25 + 7. * chance + 2.25 * pool.probability(pool.upgrades)
        } else {
            0.4
        };
        x.score = initial + option - price as f64 * 1.05;
        lines.push(x);
    }
    if let Some(c) = s
        .shop
        .iter()
        .filter(|c| {
            !c.frozen
                && c.minion()
                && c.cost > s.gold
                && c.cost < 100
                && (s.copies(c) >= 2 || c.ally_triple || build.is_some_and(|b| synergy(c, b) == 5))
        })
        .max_by_key(|c| (s.copies(c) >= 2, c.ally_triple))
    {
        let mut a = action("FREEZE", c, 0);
        let (reason, bonus) = if s.copies(c) >= 2 {
            ("triple", 7.)
        } else if c.ally_triple {
            ("partner triple", 3.)
        } else {
            ("build engine", 2.5)
        };
        a.detail = format!("Hold shop for {reason} · {}g next purchase", c.cost);
        let mut x = base.next(a);
        x.score = initial + bonus;
        lines.push(x);
    }
    lines.push(base);
    lines.sort_by(|a, b| {
        b.score.total_cmp(&a.score).then_with(|| {
            a.actions
                .first()
                .map(|x| &x.text)
                .cmp(&b.actions.first().map(|x| &x.text))
        })
    });
    if let Some(enemy) = seen.filter(|e| {
        e.usable(s.turn)
            && !e.board.is_empty()
            && combat::omitted(&s.board, &e.board).is_none()
            && combat::wave_blockers(e).next().is_none()
    }) {
        lines.truncate(9);
        let teams = partner.seen.zip(partner.rival).filter(|(ally, other)| {
            s.mode == "duos"
                && s.next != s.next_partner
                && [*ally, *other].iter().all(|v| {
                    v.usable(s.turn)
                        && !v.board.is_empty()
                        && combat::omitted(&v.board, &[]).is_none()
                })
                && lines.iter().all(|x| !x.state.board.is_empty())
        });
        let comparable = lines
            .iter()
            .all(|x| combat::omitted(&x.state.board, &[]).is_none());
        if comparable {
            let late = s.turn >= 9
                && enemy.tier > 0
                && (s.mode == "solo" || teams.is_some_and(|(_, other)| other.tier > 0));
            let n = if late { 160 } else { 80 };
            // Every line meets the same boards and the same luck.
            lines.par_iter_mut().for_each(|x| {
                let st = &x.state;
                let mut pass_forecast = None;
                let team = teams.and_then(|(ally, other)| {
                    let us = crate::log::Seen {
                        turn: s.turn,
                        board: st.board.clone(),
                        deity: st.deity,
                        gems: st.gems,
                        ..Default::default()
                    };
                    // A pass does not guarantee a play. Only give partial
                    // credit, and never assume a partner will sell a minion.
                    if ally.board.len() < 7
                        && s.next > 0
                        && s.next_partner > 0
                        && let Some(action) = x.actions.iter().find(|a| a.kind == "PASS")
                        && let Some(card) = s.get(action.target_entity_id)
                        && crate::replacement::eligible_pass(card, ally)
                    {
                        let mut partner_board = ally.clone();
                        let mut received = card.clone();
                        received.zone_position = partner_board.board.len() as i32 + 1;
                        partner_board.board.push(received);
                        pass_forecast = combat::team_forecast(
                            [&us, &partner_board, enemy, other],
                            cat,
                            false,
                            n,
                            st.hp(),
                            st.damage_cap,
                        );
                    }
                    combat::team_forecast(
                        [&us, ally, enemy, other],
                        cat,
                        false,
                        n,
                        st.hp(),
                        st.damage_cap,
                    )
                });
                let weight = if s.hp() <= 15 { 0.04 } else { 0.015 };
                if let (Some(baseline), Some(played)) = (&team, pass_forecast) {
                    let [w, _, l] = baseline.odds;
                    let [pw, _, pl] = played.odds;
                    let swing = (pw - pl) - (w - l);
                    if swing.abs() >= 12 {
                        x.score += (swing as f64 * weight * 0.5).clamp(-1., 1.);
                        if let Some(a) = x.actions.iter_mut().find(|a| a.kind == "PASS") {
                            a.detail += &format!(" · Team win {w}% → {pw}% if played");
                        }
                    }
                }
                let estimate = team.unwrap_or_else(|| combat::solo_samples(st, enemy, cat, n));
                let [w, _, l] = estimate.odds;
                x.score += (w - l) as f64 * weight;
                if late {
                    x.score -= crate::endgame::survival_penalty(st, &estimate);
                }
            });
        }
        lines.sort_by(|a, b| b.score.total_cmp(&a.score));
    }
    // Local board strength only breaks close calls after out-of-sample validation.
    if let Some(model) = personal
        && let Some(before) = model.estimate(s)
    {
        let best = lines[0].score;
        for line in &mut lines {
            if best - line.score > 1.
                || line.actions.is_empty()
                || line.actions.iter().any(|a| a.kind == "PASS")
            {
                continue;
            }
            if let Some(after) = model.estimate(&line.state) {
                let bonus = ((after - before) * 3.).clamp(-0.45, 0.45);
                line.score += bonus;
                if bonus.abs() >= 0.05 {
                    line.actions[0].detail += &format!(" · local board model {bonus:+.2} pts");
                }
            }
        }
        lines.sort_by(|a, b| b.score.total_cmp(&a.score));
    }
    let mut winner = lines.remove(0);
    let triple_reveal = winner.actions.last().is_some_and(|a| {
        a.kind == "BUY"
            && winner
                .state
                .get(a.target_entity_id)
                .is_some_and(|c| winner.state.copies(c) >= 2)
    });
    if !triple_reveal
        && let Some(hint) = hold_hint(&winner.state)
        && let Some(first) = winner.actions.first_mut()
    {
        if first.kind == "PLAY"
            && let Some(card) = s.get(first.target_entity_id)
            && shredder_targets(&winner.state)
                .iter()
                .any(|(c, weight)| c.name == card.name && *weight == 1.)
        {
            first.detail += &format!(" · Keep the other {} in hand for Shredder", card.name);
        } else {
            first.detail += &format!(" · {hint}");
        }
    }
    let mut distinct = HashSet::new();
    let ranked = std::iter::once(&winner)
        .chain(lines.iter())
        .filter(|x| !x.actions.is_empty() && distinct.insert(x.actions[0].text.as_str()))
        .take(4)
        .map(|line| {
            let a = &line.actions[0];
            crate::decision::OptionScore {
                text: a.text.clone(),
                reason: std::iter::once(a)
                    .chain(
                        line.actions
                            .iter()
                            .skip(1)
                            .filter(|other| matches!(other.kind, "LEVEL" | "PASS")),
                    )
                    .map(|x| x.detail.as_str())
                    .collect::<Vec<_>>()
                    .join(" · "),
                sequence: line.actions.iter().map(|a| a.text.clone()).collect(),
                points: line.score - winner.score,
                gold_left: line.state.gold,
                board_delta: crate::decision::stats(&line.state.board)
                    - crate::decision::stats(&s.board),
            }
        })
        .collect::<Vec<_>>();
    let passing = winner.actions.iter().any(|a| a.kind == "PASS");
    if let Some(a) = winner.actions.first_mut() {
        let reveal = s
            .get(a.target_entity_id)
            .is_some_and(|c| matches!(c.card_id.as_str(), "BG28_512" | "BG28_504" | "BG33_101"));
        let confidence = match ranked.get(1) {
            _ if reveal => "Random outcome",
            None => "Only scored line",
            Some(alt) if alt.points > -1. => "Close call",
            Some(_) if matches!(a.kind, "ROLL" | "FREEZE" | "PASS") || passing => "Conditional",
            Some(alt) if alt.points <= -4. => "Clear lead",
            _ => "Moderate lead",
        };
        a.comparison = crate::decision::Comparison {
            confidence: confidence.into(),
            choices: ranked,
        };
    }
    if let Some(first) = winner.actions.first()
        && first.kind == "PLAY"
        && s.get(first.target_entity_id).is_some_and(Card::minion)
        && let Some(buff) = winner
            .actions
            .iter()
            .skip(1)
            .filter(|a| a.kind == "PLAY")
            .filter_map(|a| s.get(a.target_entity_id))
            .find(|c| !c.minion() && effects(c, cat).iter().any(|e| e.kind == "BOARD_BUFF"))
    {
        winner.actions[0].detail += &format!(" · Play before {} to include this minion", buff.name);
    }
    if !winner.actions.is_empty() {
        alternatives.extend(
            lines
                .into_iter()
                .filter(|x| !x.actions.is_empty())
                .take(2)
                .map(|x| x.actions[0].clone()),
        );
    }
    winner.actions
}
pub fn plan(s: &State, cat: &Catalog, seen: Option<&crate::log::Seen>) -> Vec<Action> {
    advise(s, cat, seen, &Partner::default(), &mut vec![])
}
/// Use the active power, since skins and replacement powers can change its owner.
pub fn power_option(
    s: &State,
    cat: &Catalog,
    seen: Option<&crate::log::Seen>,
) -> Option<(Action, bool)> {
    let p = s
        .hero_power
        .as_ref()
        .filter(|p| !s.hero_power_used && (0..=s.gold).contains(&p.cost))?;
    let mut a = action("POWER", p, p.cost);
    let mut priority = false;
    a.detail = format!("Hero power · {}g", p.cost);
    if matches!(p.name.as_str(), "I Spy" | "The Galaxy's Lens" | "Imprison") && s.hand.len() >= 10 {
        return None;
    }
    match p.name.as_str() {
        "I Spy" => {
            a.detail = format!(
                "{}g · Discover a plain copy from the next opponent.",
                p.cost
            );
            if let Some(enemy) = seen.filter(|e| (1..=2).contains(&(s.turn - e.turn))) {
                let copies = |c: &Card| {
                    s.owned()
                        .filter(|v| v.unlocked_minion() && !v.golden && v.name == c.name)
                        .count()
                };
                if let Some(c) = enemy
                    .board
                    .iter()
                    .filter(|v| v.minion() && !v.name.is_empty() && copies(v) > 0)
                    .max_by_key(|v| copies(v))
                {
                    let triple = copies(c) >= 2;
                    a.detail = format!(
                        "{}g · {} seen T{} · possible {} if offered",
                        p.cost,
                        c.name,
                        enemy.turn,
                        if triple { "triple" } else { "pair" }
                    );
                    priority = triple && s.hp() > 15 && s.gold - p.cost >= 3;
                }
            }
        }
        "The Galaxy's Lens" => {
            let name = s.last_tavern_spell.as_ref()?;
            a.detail = format!(
                "{}g · Last observed Tavern spell · {name}. Copy before casting another.",
                p.cost
            );
            priority = p.cost == 0 && s.hand.len() < 9;
        }
        "Imprison" => {
            let build = fit(&s.board, cat).map(|x| x.0);
            let target = s
                .shop
                .iter()
                .filter(|c| {
                    p.targets.contains(&c.entity_id)
                        && c.entity_id > 0
                        && c.minion()
                        && c.cost > p.cost
                        && c.cost < 100
                })
                .filter(|c| s.copies(c) < 2 || s.gold < c.cost)
                .max_by_key(|c| {
                    (
                        s.copies(c),
                        build.map_or(0, |b| synergy(c, b)),
                        c.tier,
                        c.attack + c.health,
                    )
                })?;
            if s.hp() <= 15
                || (s.copies(target) == 0
                    && !build.is_some_and(|b| synergy(target, b) >= 3)
                    && target.tier < s.tavern_tier)
            {
                return None;
            }
            a.effect_target_entity_id = target.entity_id;
            a.text = format!("Imprison {}", target.name);
            a.detail = format!(
                "Shop {} · {}g · occupies a hand slot until T{}",
                target.zone_position,
                p.cost,
                s.turn + 2
            );
        }
        _ => {}
    }
    Some((a, priority))
}

pub fn power_timing(s: &State, plan: &[Action], cat: &Catalog) -> Option<String> {
    let p = s.hero_power.as_ref()?;
    let first = plan.first()?;
    if first.kind == "POWER"
        || s.hero_power_used
        || s.hand.len() >= 10
        || p.cost > s.gold
        || !matches!(p.name.as_str(), "I Spy" | "The Galaxy's Lens" | "Imprison")
    {
        return None;
    }
    power_option(s, cat, None)?;
    let mut left = s.gold;
    let mut hand = s.hand.len();
    for a in plan {
        if p.name == "The Galaxy's Lens"
            && a.kind == "PLAY"
            && let Some(name) = s.last_tavern_spell.as_deref()
            && let Some(c) = s
                .get(a.target_entity_id)
                .filter(|c| c.name != name && cat.description(c).is_some_and(|d| d.is_pool_spell))
        {
            return Some(format!(
                "Copy {name} for {}g before casting {} if you want to keep it.",
                p.cost, c.name
            ));
        }
        if a.kind == "ROLL" && p.name == "Imprison" {
            return Some("Refreshing replaces the current Imprison targets.".into());
        }
        if !matches!(a.kind, "FREEZE" | "END_TURN") {
            left -= a.cost;
            if a.kind == "LEVEL" && s.hero.as_deref() == Some("Forest Warden Omu") {
                left += 2;
            }
        }
        if left < p.cost {
            return Some(format!(
                "{} leaves {left}g. {} costs {}g.",
                a.text, p.name, p.cost
            ));
        }
        match a.kind {
            "BUY" => hand += 1,
            "PLAY" | "PASS" => hand = hand.saturating_sub(1),
            _ => {}
        }
        if hand == 10 {
            return Some(format!(
                "{} fills the hand. Leave a slot for {}.",
                a.text, p.name
            ));
        }
        if a.kind == "PLAY" && s.get(a.target_entity_id).is_some_and(|c| !c.minion()) {
            break;
        }
    }
    None
}

pub fn advise(
    s: &State,
    cat: &Catalog,
    seen: Option<&crate::log::Seen>,
    partner: &Partner,
    alternatives: &mut Vec<Action>,
) -> Vec<Action> {
    advise_with_model(s, cat, seen, partner, alternatives, None)
}
pub fn advise_with_model(
    s: &State,
    cat: &Catalog,
    seen: Option<&crate::log::Seen>,
    partner: &Partner,
    alternatives: &mut Vec<Action>,
    personal: Option<&crate::coach::Model>,
) -> Vec<Action> {
    alternatives.clear();
    if s.alternate && !s.choices.is_empty() {
        return warp_plan(s, cat, alternatives);
    }
    if !s.choices.is_empty() {
        if let Some(offer) = ranked_offers(s, cat).first() {
            let c = offer.card;
            let cost = if c.card_type == "BATTLEGROUND_TRINKET" {
                c.cost
            } else {
                0
            };
            let mut a = action("PICK", c, cost);
            let text = cat.description(c).map_or("", |d| d.text.as_str());
            a.detail = [offer.reason.as_str(), text]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            return vec![a];
        }
        return vec![];
    }
    if s.phase != "recruit" || !s.valid() || s.hp() <= 0 || s.alternate || s.tavern_tier < 1 {
        return vec![];
    }
    let moves = search(s, personal, cat, seen, partner, alternatives);
    let power = power_option(s, cat, seen);
    if !moves.is_empty() {
        if let Some((a, priority)) = &power
            && s.hero_power.as_ref().is_some_and(|p| {
                matches!(p.name.as_str(), "I Spy" | "The Galaxy's Lens" | "Imprison")
            })
        {
            let guaranteed = s.shop.iter().any(|c| c.cost <= s.gold && s.copies(c) >= 2);
            let reserve = s.gold - moves.iter().map(|v| v.cost).sum::<i32>();
            let save_copy = s
                .hero_power
                .as_ref()
                .is_some_and(|p| p.name == "The Galaxy's Lens")
                && s.last_tavern_spell.as_deref() == Some("Strike Oil")
                && a.cost <= 1
                && s.hand.len() < 9
                && s.hp() > 15
                && reserve >= a.cost
                && moves.iter().any(|v| {
                    v.kind == "PLAY"
                        && s.get(v.target_entity_id).is_some_and(|c| {
                            c.name != "Strike Oil"
                                && cat.description(c).is_some_and(|d| d.is_pool_spell)
                        })
                });
            if (*priority || save_copy) && !guaranteed && !matches!(moves[0].kind, "SELL" | "PASS")
            {
                alternatives.insert(0, moves[0].clone());
                alternatives.truncate(2);
                return vec![a.clone()];
            }
            alternatives.truncate(1);
            alternatives.push(a.clone());
        }
        return moves;
    }
    for c in s.board.iter().filter(|c| c.active && c.cost <= s.gold) {
        let Some(d) = cat.description(c) else {
            continue;
        };
        let mut a = action("ACTIVATE", c, c.cost);
        if d.text.contains("Blood Gems on another minion") {
            if let Some(t) = s
                .board
                .iter()
                .filter(|v| c.targets.contains(&v.entity_id))
                .max_by_key(|v| v.attack + v.health)
            {
                target(&mut a, t);
                return vec![a];
            }
        } else if (d.text.contains("Tavern Dish Bananas") && s.hand.len() <= 7)
            || (d.text.contains("Get a plain copy") && s.hand.len() < 10 && s.board.len() > 1)
        {
            return vec![a];
        }
    }
    if let Some((a, _)) = power {
        return vec![a];
    }
    if let Some(hint) = hold_hint(s)
        && s.gold < crate::economy::Budget::new(s).reserve
        && s.free_refreshes == 0
    {
        return vec![Action {
            kind: "END_TURN",
            text: "Keep in hand".into(),
            detail: hint,
            ..Default::default()
        }];
    }
    if refresh_price(s) <= s.gold
        && !s
            .shop
            .iter()
            .any(|c| s.copies(c) >= 2 || c.ally_triple || c.frozen)
    {
        return vec![refresh(s)];
    }
    vec![Action {
        kind: "END_TURN",
        text: "Ready for combat".into(),
        detail: "Check positioning before combat".into(),
        ..Default::default()
    }]
}
/// Buy the best complete basket. Alternatives are other whole baskets.
fn warp_plan(s: &State, cat: &Catalog, alternatives: &mut Vec<Action>) -> Vec<Action> {
    let ranked = crate::timewarp::baskets(s, cat);
    let Some(best) = ranked.first() else {
        return vec![];
    };
    let plan = best
        .ids
        .iter()
        .zip(&best.reasons)
        .enumerate()
        .filter_map(|(i, (id, reason))| {
            let c = s.get(*id)?;
            let mut a = action("PICK", c, c.cost);
            a.detail = format!("Offer {} · {} Chronum", c.zone_position, c.cost);
            if i == 0 && best.ids.len() > 1 {
                a.detail += &format!(" · Take both: {}", crate::timewarp::label(s, best));
            }
            if !reason.is_empty() {
                a.detail += &format!(" · {reason}");
            }
            if best.cost < s.gold && i + 1 == best.ids.len() {
                a.detail += " · Leftover Chronum is lost";
            }
            Some(a)
        })
        .collect::<Vec<_>>();
    for other in ranked
        .iter()
        .skip(1)
        .filter(|b| !best.ids.iter().all(|id| b.ids.contains(id)))
        .filter(|b| b.cost == best.cost)
        .take(2)
    {
        if let Some(c) = other.ids.first().and_then(|id| s.get(*id)) {
            let mut a = action("PICK", c, c.cost);
            a.text = format!("Pick {}", crate::timewarp::label(s, other));
            a.detail = format!("{:+.1} pts vs the best basket", other.score - best.score);
            alternatives.push(a);
        }
    }
    let mut plan = plan;
    if let Some(first) = plan.first_mut() {
        let gap = ranked
            .iter()
            .find(|b| b.cost == best.cost && b.ids != best.ids)
            .map(|b| best.score - b.score);
        first.comparison = crate::decision::Comparison {
            confidence: match gap {
                None => "Only scored line",
                Some(g) if g < 1. => "Close call",
                Some(g) if g < 4. => "Moderate lead",
                _ => "Clear lead",
            }
            .into(),
            choices: ranked
                .iter()
                .filter(|b| b.cost == best.cost)
                .take(4)
                .map(|b| crate::decision::OptionScore {
                    text: format!("Pick {}", crate::timewarp::label(s, b)),
                    reason: b
                        .reasons
                        .iter()
                        .filter(|r| !r.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" / "),
                    sequence: vec![],
                    points: b.score - best.score,
                    gold_left: s.gold - b.cost,
                    board_delta: 0,
                })
                .collect(),
        };
    }
    plan
}
fn refresh(s: &State) -> Action {
    let price = refresh_price(s);
    let cost = if price == 0 {
        "Free refresh".into()
    } else {
        format!("{price}g refresh")
    };
    Action {
        kind: "ROLL",
        text: "Refresh".into(),
        detail: format!("{cost} · {}", crate::economy::Budget::new(s).hint()),
        cost: price,
        ..Default::default()
    }
}
/// The start of a text, cut between two words.
fn brief(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let head = text.chars().take(most).collect::<String>();
    let head = head.rsplit_once(' ').map_or(head.as_str(), |(h, _)| h);
    format!("{}…", head.trim_end_matches([' ', ',', '.', ':', ';']))
}
pub fn refresh_price(s: &State) -> i32 {
    if s.free_refreshes > 0 {
        return 0;
    }
    paid_refresh_price(s)
}
pub fn paid_refresh_price(s: &State) -> i32 {
    s.refresh_cost.filter(|p| *p > 0).unwrap_or(
        if s.hero.as_deref() == Some("Millhouse Manastorm") {
            2
        } else {
            1
        },
    )
}
pub fn hero_tip(s: &State) -> Option<&'static str> {
    match s.hero.as_deref()? {
        "Farseer Nobundo" => Some("Cast your best spell last so the Lens can copy it."),
        "Star Scout Scabbs" | "Scabbs Cutterbutter" => {
            Some("Check the next opponent before spending on I Spy.")
        }
        "Tockatus" | "Tickatus" if s.turn % 4 == 3 => {
            Some("Darkmoon Prize next turn · keep your options open.")
        }
        "Buttons" if s.turn == 7 => Some("Plan around the Greater Trinket purchase next turn."),
        "Genn, Worgen King" if s.turn <= 4 => {
            Some("Stay flexible until both turn-four powers are known.")
        }
        "Forest Warden Omu" => Some("Count the two-gold refund when planning a level."),
        "Trade Prince Gallywix" => Some("Cycle expendable minions for extra gold next turn."),
        "Reno Jackson" => Some("Save the golden upgrade for a scaling engine."),
        "Millhouse Manastorm" => Some("Refresh costs as much as a minion. Prioritize useful buys."),
        _ => None,
    }
}
/// Approximate weighted odds. The hidden shared pool is unavailable.
pub fn roll_odds(s: &State, cat: &Catalog, b: &Build) -> Option<(usize, f64)> {
    let pool = crate::decision::Pool::estimate(s, cat, Some(b), false);
    (pool.names > 0 && pool.slots > 0).then(|| (pool.names, pool.chance() * 100.))
}
