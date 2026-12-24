//! One player's side of the recruit phase.
use super::{
    rules::{Kind, Rules},
    script::*,
};
use crate::model::{Card, State};
use std::collections::HashMap;

pub const BOARD: usize = 7;
pub const HAND: usize = 10;
/// Measured in recorded games. Index is the current Tavern Tier.
pub const SHOP_MINIONS: [usize; 8] = [0, 3, 4, 4, 5, 5, 6, 6];
/// Price of the next upgrade right after reaching a tier.
pub const UPGRADE: [i32; 8] = [0, 5, 7, 10, 13, 13, 0, 0];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    pub id: Id,
    pub uid: i32,
    pub a: i32,
    pub h: i32,
    pub kw: u16,
    /// Keywords that disappear at the start of the next turn.
    pub temp: u16,
    pub cost: i32,
    /// What an effect took off its price.
    pub off: i32,
    pub golden: bool,
    pub locked: bool,
    /// Extra stats on one spell, beyond what the player's bonuses give.
    pub bonus: (i32, i32),
    /// The tier a Triple Reward discovers from.
    pub tier: i32,
    pub frozen: bool,
    /// The card's own changing numbers, such as an improved bonus.
    pub n: Option<(i32, i32)>,
    /// Stats gained at the end of every turn from an attached effect.
    pub growth: (i32, i32),
    /// Attached "Deathrattle: Summon one 1/1 Skeleton."
    pub rituals: u16,
    /// Scripts of minions magnetized to this one.
    pub parts: Vec<Id>,
    pub used: bool,
    /// Its mission is complete.
    pub done: bool,
    /// Extra stats at the next turn start if the fight is won.
    pub if_won: (i32, i32),
    /// Turns until a locked card opens. Zero when nobody knows.
    pub wait: i32,
    /// Progress of a mission that counts what happens in fights.
    pub mission: i32,
    /// Turns this player has had it.
    pub age: i32,
    /// How often its limited trigger worked this turn.
    pub hits: i32,
}
impl Unit {
    /// Another card in hand that does the same.
    pub fn like(&self, o: &Self) -> bool {
        let key = |u: &Self| {
            (
                u.id, u.a, u.h, u.kw, u.golden, u.locked, u.n, u.bonus, u.tier,
            )
        };
        key(self) == key(o)
            && (self.growth, self.rituals, &self.parts) == (o.growth, o.rituals, &o.parts)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fight {
    #[default]
    Unknown,
    Win,
    Loss,
    Tie,
}
/// What a pending choice does with the chosen card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pending {
    #[default]
    None,
    ToHand,
    /// Goes to hand, locked for a number of turns.
    Locked(i32),
    /// Goes to hand and costs Health equal to its tier.
    Bill,
    /// Attaches to this minion.
    Attach(i32),
    /// Replaces this minion and fixes its stats.
    Into(i32, i32, i32),
    /// Kept for later by a Hero Power.
    Promise,
    /// Goes to hand, and the partner gets the others.
    Share,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub turn: i32,
    pub gold: i32,
    pub hp: i32,
    pub armor: i32,
    pub tier: i32,
    pub upgrade: Option<i32>,
    /// Gold off every upgrade, which only varied training games have.
    pub rebate: i32,
    pub refresh_cost: i32,
    pub free: i32,
    pub board: Vec<Unit>,
    pub hand: Vec<Unit>,
    pub shop: Vec<Unit>,
    pub choices: Vec<Unit>,
    pub pending: Pending,
    pub power: Option<Unit>,
    pub gems: (i32, i32),
    pub tribes: u16,
    pub frozen: bool,

    // The log does not state these directly. The engine carries them forward.
    pub spell_power: (i32, i32),
    pub auras: [(i32, i32); TRIBES.len()],
    pub tavern: Vec<(Filter, i32, i32, bool)>,
    pub gold_next: i32,
    pub gold_max: i32,
    pub discount: i32,
    /// Fodders waiting in each of the next refreshes.
    pub fodder: Vec<i32>,
    /// Effects on the next shop that come only if their minion died in the last fight.
    pub fallen: Vec<Effect>,
    /// Buffs for a random minion after every refresh.
    pub gusts: Vec<(i32, i32)>,
    /// Effects for the partner, which whoever runs the game delivers.
    pub gifts: Vec<Effect>,
    /// Effects at the start of the next turn.
    pub later: Vec<Effect>,
    /// Game-long numbers behind cards such as Ancestral Automaton. A recording
    /// does not show them, so they only count once `counting` is set.
    pub counts: [i32; COUNTS],
    pub counting: bool,
    /// Lasting bonus of every Tavern minion.
    pub tavern_all: (i32, i32),
    /// Lasting bonus of Tavern minions by type.
    pub tavern_tribe: [(i32, i32); TRIBES.len()],
    /// Growth of cards that improve their later copies.
    pub future: Vec<(Id, i32, i32)>,
    /// Gold set aside while the Timewarped Tavern sells for Chronum.
    pub bank: i32,
    pub warp: bool,
    /// Chronum left while a visit waits for another choice.
    pub purse: i32,
    /// Offers of a visit that waits for another choice.
    pub basket: Vec<Unit>,
    /// A visit is going on, even if another choice is open.
    pub visiting: bool,
    /// Extra Chronum for the next visit.
    pub saved: i32,
    /// Effects that wait until no choice is open.
    pub queue: Vec<Effect>,
    /// Keywords for the next chosen card.
    pub with_kw: u16,
    /// Effects at the start of every turn.
    pub each_turn: Vec<Effect>,
    /// Effects after every refresh.
    pub each_refresh: Vec<Effect>,
    /// The Tavern always has seven cards.
    pub full_shop: bool,
    /// Tavern spells cast this turn.
    pub spells_now: i32,
    /// Gold spent this turn.
    pub spent: i32,
    /// Stats for the next minions bought this turn, then a factor.
    pub next_buy: Vec<(i32, i32, i32)>,
    /// Tavern spells bought this turn.
    pub spells_bought: i32,
    /// A minion of the warband changes prices.
    pub priced: bool,
    pub deity: (i32, i32),
    pub passes: i32,
    pub fight: Fight,
    /// The shop was frozen when the turn ended.
    pub kept: bool,
    /// Something this turn follows rules the engine lacks.
    pub strange: Option<String>,
    /// A second Hero Power, bought in the Timewarped Tavern.
    pub second: Option<Unit>,
    pub second_used: i32,
    /// Gold next turn for winning or tying the next fight.
    pub bet: (i32, i32),
    pub health_refreshes: i32,
    pub discarded: usize,
    /// Tier of the minion a Hero Power just removed.
    pub removed_tier: i32,
    pub last_spell: Option<Id>,
    /// Uses of the Hero Power this turn.
    pub powered: i32,
    /// Minions bought this turn.
    pub bought: i32,
    /// The first minion of every turn costs nothing.
    pub first_free: bool,
    pub promised: Option<Id>,
}
impl Player {
    /// Gold to spend, also while a visit has Chronum in its place.
    pub fn wallet(&self) -> i32 {
        if self.warp { self.bank } else { self.gold }
    }
    /// Chronum left in a visit to the Timewarped Tavern.
    pub fn chronum(&self) -> i32 {
        if self.warp { self.gold } else { self.purse }
    }
    pub fn owned(&self) -> impl Iterator<Item = &Unit> {
        self.board.iter().chain(&self.hand)
    }
    pub fn passive_power(&self, rules: &Rules) -> (i32, i32) {
        self.board.iter().fold((0, 0), |t, u| {
            let p = rules.get(u.id).script.passive.spell_power;
            (t.0 + p.0, t.1 + p.1)
        })
    }
    pub fn power(&self, rules: &Rules) -> (i32, i32) {
        let p = self.passive_power(rules);
        (p.0 + self.spell_power.0, p.1 + self.spell_power.1)
    }
    /// What this player's lasting effects add to a card wherever it is.
    pub fn aura(&self, tribes: u16) -> (i32, i32) {
        self.auras
            .iter()
            .enumerate()
            .filter(|(n, _)| tribes & (1 << n) != 0)
            .fold((0, 0), |t, (_, v)| (t.0 + v.0, t.1 + v.1))
    }
    pub fn in_tavern(&self, tribes: u16, kw: u16, tier: i32) -> (i32, i32) {
        self.tavern
            .iter()
            .filter(|x| accepts(&x.0, tribes, kw, tier))
            .fold(self.lasting(tribes), |t, v| (t.0 + v.1, t.1 + v.2))
    }
    /// Tavern bonuses that were read off the shop rather than caused here.
    fn lasting(&self, tribes: u16) -> (i32, i32) {
        self.tavern_tribe
            .iter()
            .enumerate()
            .filter(|(n, _)| tribes & (1 << n) != 0)
            .fold(self.tavern_all, |t, (_, v)| (t.0 + v.0, t.1 + v.1))
    }
}
pub fn accepts(f: &Filter, tribes: u16, kw: u16, tier: i32) -> bool {
    (f.tribe == ANY || f.tribe & tribes != 0)
        && (f.kw == 0 || f.kw & kw != 0)
        && (f.tiers.0..=f.tiers.1).contains(&tier)
}

fn unit(c: &Card, rules: &Rules) -> Option<Unit> {
    let id = rules.id(&c.card_id)?;
    let mut kw = rules.get(id).kw & !BONUS;
    for (on, bit) in [
        (c.taunt, TAUNT),
        (c.divine_shield, SHIELD),
        (c.reborn, REBORN),
        (c.windfury, WINDFURY),
        (c.venomous || c.poisonous, VENOMOUS),
    ] {
        if on {
            kw |= bit
        }
    }
    Some(Unit {
        id,
        uid: c.entity_id,
        a: c.attack,
        h: c.health,
        kw,
        cost: c.cost,
        golden: c.golden,
        locked: c.restriction().is_some(),
        frozen: c.frozen,
        n: c.script_stats,
        rituals: c.rituals.unwrap_or(0),
        // The printed bonus disappears once this mission is complete.
        done: c.script_stats.is_none() && rules.get(id).script.effects(When::BoardFull).count() > 0,
        ..Default::default()
    })
}
/// Reads a recorded position. Cards the table does not know are returned by name.
pub fn observe(s: &State, rules: &Rules, before: Option<&Player>) -> (Player, Vec<String>) {
    let mut unknown = vec![];
    let mut row = |cards: &[Card]| -> Vec<Unit> {
        cards
            .iter()
            .filter_map(|c| {
                let u = unit(c, rules);
                if u.is_none() {
                    unknown.push(c.name.clone())
                }
                u
            })
            .collect()
    };
    let hidden = before.cloned().unwrap_or_default();
    let mut p = Player {
        turn: s.turn,
        gold: s.gold,
        hp: s.health,
        armor: s.armor,
        tier: s.tavern_tier,
        upgrade: s.tavern_upgrade_cost,
        refresh_cost: 1,
        free: s.free_refreshes,
        board: row(&s.board),
        hand: row(&s.hand),
        shop: row(&s.shop),
        choices: row(&s.choices),
        power: s.hero_power.as_ref().and_then(|c| unit(c, rules)),
        gems: s.gems,
        tribes: s.available_tribes.iter().fold(0, |m, t| m | tribe_bit(t)),
        ..hidden
    };
    if let Some(id) = s.last_tavern_spell.as_deref().and_then(|n| rules.named(n)) {
        p.last_spell = Some(id)
    }
    // Unit details that only the engine knew.
    let old: HashMap<i32, &Unit> = before
        .into_iter()
        .flat_map(|b| b.owned().chain(&b.shop))
        .map(|u| (u.uid, u))
        .collect();
    let tier = p.tier;
    // A fight gives every minion a new identity but keeps their order. The
    // engine cannot know the identity of a card it just made either.
    let mut moved: Vec<&Unit> = before
        .into_iter()
        .flat_map(|b| b.board.iter().chain(&b.hand))
        .filter(|u| !s.board.iter().chain(&s.hand).any(|c| c.entity_id == u.uid))
        .collect();
    for u in p.board.iter_mut().chain(&mut p.hand).chain(&mut p.shop) {
        let same = old.get(&u.uid).copied().or_else(|| {
            let n = moved
                .iter()
                .position(|o| o.id == u.id && o.golden == u.golden)?;
            Some(moved.remove(n))
        });
        if let Some(o) = same {
            u.n = u.n.or(o.n);
            u.if_won = o.if_won;
            u.used = o.used;
            u.done |= o.done;
            u.growth = o.growth;
            u.rituals = u.rituals.max(o.rituals);
            u.wait = o.wait;
            u.mission = o.mission;
            u.parts = o.parts.clone();
            u.temp = o.temp & u.kw;
            u.tier = o.tier
        }
        if u.tier == 0 {
            u.tier = (tier + 1).min(6)
        }
    }
    let warp = p.pending == Pending::None && s.choices.iter().any(|c| c.cost > 0);
    // The Timewarped Tavern opens while minions still show their fight stats.
    if warp
        && let Some(b) = before
        && b.board.len() == p.board.len()
        && b.board.iter().zip(&p.board).all(|(x, y)| x.id == y.id)
    {
        for (u, o) in p.board.iter_mut().zip(&b.board) {
            (u.a, u.h, u.kw) = (o.a, o.h, o.kw)
        }
    }
    // Spells print their real stats, which reveals the player's spell bonus.
    let seen: Vec<(i32, i32, i32)> = s
        .hand
        .iter()
        .chain(&s.shop)
        .filter_map(|c| {
            let d = rules.get(rules.id(&c.card_id)?);
            let (a, h) = c.script_stats.filter(|_| d.kind == Kind::TavernSpell)?;
            let base = d.spell_stats()?;
            Some((c.entity_id, a - base.0, h - base.1))
        })
        .collect();
    if let (Some(a), Some(h)) = (
        seen.iter().map(|x| x.1).min(),
        seen.iter().map(|x| x.2).min(),
    ) {
        let passive = p.passive_power(rules);
        p.spell_power = (a - passive.0, h - passive.1);
        for u in p.hand.iter_mut().chain(&mut p.shop) {
            if let Some(x) = seen.iter().find(|x| x.0 == u.uid) {
                u.bonus = (x.1 - a, x.2 - h)
            }
        }
    }
    if p.choices.is_empty() {
        calibrate(&mut p, rules, before)
    }
    // The shop is hidden while a choice is open.
    if !p.choices.is_empty()
        && p.shop.is_empty()
        && let Some(b) = before
    {
        p.shop = b.shop.clone()
    }
    if p.choices.is_empty() {
        p.pending = Pending::None;
        p.visiting = false;
        p.with_kw = 0;
        p.queue.clear();
        p.basket.clear()
    }
    p.warp = warp;
    (p, unknown)
}

/// Fights and partners change lasting bonuses without a visible action.
///
/// Cards in the shop print those bonuses. When they disagree with what the
/// engine expected, take the smallest change that explains the most cards.
fn calibrate(p: &mut Player, rules: &Rules, before: Option<&Player>) {
    let rest: Vec<(u16, i32, i32)> = p
        .shop
        .iter()
        .filter_map(|u| {
            let d = rules.get(u.id);
            if !d.minion() || d.script.passive.scales.is_some() || u.golden != d.golden {
                return None;
            }
            // A card that stayed may carry a bonus of its own.
            if let Some(o) = before.and_then(|b| b.shop.iter().find(|o| o.uid == u.uid)) {
                return Some((d.tribes, u.a - o.a, u.h - o.h));
            }
            let (x, y) = (p.aura(d.tribes), p.in_tavern(d.tribes, d.kw, d.tier));
            Some((d.tribes, u.a - d.a - x.0 - y.0, u.h - d.h - x.1 - y.1))
        })
        .collect();
    if rest.iter().all(|x| (x.1, x.2) == (0, 0)) {
        return;
    }
    let grows = |t: u16| {
        // Types whose cards hand out lasting bonuses of their own.
        t & (tribe_bit("BEAST") | tribe_bit("UNDEAD") | tribe_bit("ELEMENTAL")) != 0
    };
    let mut options: Vec<(i32, i32)> = vec![(0, 0)];
    options.extend(rest.iter().map(|x| (x.1, x.2)));
    let best = options
        .into_iter()
        .filter(|o| p.tavern_all.0 + o.0 >= 0 && p.tavern_all.1 + o.1 >= 0)
        .map(|o| {
            let mut add = [(0, 0); TRIBES.len()];
            let mut wrong = 0;
            for x in rest.iter().filter(|x| x.0.count_ones() == 1) {
                let i = x.0.trailing_zeros() as usize;
                let v = (x.1 - o.0, x.2 - o.1);
                // One card on its own is more likely an individual bonus.
                let alike = rest
                    .iter()
                    .filter(|y| y.0 & x.0 != 0 && (y.1, y.2) == (x.1, x.2));
                if !grows(x.0) && alike.count() < 2 {
                    continue;
                }
                let now = if grows(1 << i) {
                    p.auras[i]
                } else {
                    p.tavern_tribe[i]
                };
                let sum = (now.0 + v.0, now.1 + v.1);
                if add[i] == (0, 0) && sum.0 >= 0 && sum.1 >= 0 {
                    add[i] = v
                }
            }
            let mut plain = 0;
            for x in &rest {
                let t = add
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| x.0 & (1 << i) != 0)
                    .fold(o, |t, (_, v)| (t.0 + v.0, t.1 + v.1));
                wrong += usize::from(t != (x.1, x.2));
                plain += usize::from(!grows(x.0) && o == (0, 0) && (x.1, x.2) != (0, 0))
            }
            let changes = add.iter().filter(|v| **v != (0, 0)).count() + usize::from(o != (0, 0));
            ((wrong, changes, plain), o, add)
        })
        .min_by_key(|x| x.0);
    let Some((_, all, tribes)) = best else { return };
    p.tavern_all.0 += all.0;
    p.tavern_all.1 += all.1;
    for (i, x) in tribes.into_iter().enumerate() {
        let v = if grows(1 << i) {
            &mut p.auras[i]
        } else {
            &mut p.tavern_tribe[i]
        };
        v.0 += x.0;
        v.1 += x.1
    }
}
