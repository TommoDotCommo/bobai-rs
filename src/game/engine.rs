//! Applies recruit actions to a player.
use super::{
    power,
    rare::{self, Per},
    rules::{CardDef, Kind, Rules},
    script::*,
    state::*,
    timewarp::Extra,
};
use crate::combat::{Cue, Spoils};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Buy(i32),
    /// Hand card, target, and the board position counted from one.
    Play(i32, i32, usize),
    Sell(i32),
    Roll,
    Level,
    Freeze,
    Power(i32),
    Activate(i32, i32),
    Move(i32, usize),
    Pass(i32),
    Pick(i32),
    /// The second Hero Power.
    Second(i32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Hand,
    Shop,
    Choices,
    Board,
    /// Cast right away, so nobody sees the card itself.
    Nowhere,
}
/// Every random or open decision goes through here, so a recording can be
/// replayed with the outcomes that really happened.
pub trait Chance {
    /// Picks one of `n` equally likely options.
    fn pick(&mut self, n: usize) -> usize;
    /// Picks a card that arrives at `place`.
    fn card(&mut self, options: &[Id], place: Place) -> Option<Id>;
}
pub struct Engine<'a> {
    pub rules: &'a Rules,
    pub p: &'a mut Player,
    pub chance: &'a mut dyn Chance,
    /// Effects that ran into something the engine does not model.
    pub gaps: Vec<String>,
    /// Which half of a Choose One card to use. Drawn at random when unset.
    pub choice: Option<usize>,
    uid: i32,
    depth: usize,
    /// Stats of the last minion a Demon consumed.
    eaten: (i32, i32),
    sold: Option<Unit>,
    /// The card that set off the current trigger.
    pub(super) subject: Option<Unit>,
    /// Tier of the card just played.
    pub(super) played: i32,
    /// What a minion just gained.
    pub(super) gained: (i32, i32),
    rewound: bool,
    acting: Option<Id>,
    /// Where in hand the last discarded card was.
    pub(super) spot: usize,
}
type Done = Result<(), &'static str>;
/// Opens after five turns.
const LOCKBOX: &str = "BG36_520t";

fn add(v: &mut (i32, i32), x: (i32, i32)) {
    v.0 += x.0;
    v.1 += x.1
}
impl<'a> Engine<'a> {
    pub fn new(rules: &'a Rules, p: &'a mut Player, chance: &'a mut dyn Chance) -> Self {
        Self {
            // Cards made earlier keep their negative numbers.
            uid: p
                .owned()
                .chain(&p.shop)
                .chain(&p.choices)
                .map(|u| u.uid)
                .fold(0, i32::min),
            rules,
            p,
            chance,
            gaps: vec![],
            choice: None,
            depth: 0,
            eaten: (0, 0),
            sold: None,
            subject: None,
            spot: 0,
            played: 0,
            gained: (0, 0),
            rewound: false,
            acting: None,
        }
    }
    pub fn apply(&mut self, act: Act) -> Done {
        // The log can show three copies just before they combine.
        self.triples();
        let done = match act {
            Act::Buy(id) => self.buy(id),
            Act::Play(id, target, at) => self.play(id, target, at),
            Act::Sell(id) => self.sell(id),
            Act::Roll => self.roll(),
            Act::Level => self.level(),
            Act::Freeze => {
                self.p.frozen = !self.p.frozen;
                Ok(())
            }
            Act::Power(target) => self.power(target),
            Act::Activate(id, target) => self.activate(id, target),
            Act::Move(id, at) => self.shift(id, at),
            Act::Pass(id) => self.pass(id),
            Act::Pick(id) => self.choose(id),
            Act::Second(target) => self.second(target),
        };
        self.reprice();
        done
    }
    /// The change to the next turn when nothing is known about the fight.
    pub fn next_turn(&mut self) {
        self.end_turn();
        self.begin_turn()
    }
    /// End-of-turn effects. The board fights exactly as this leaves it.
    pub fn end_turn(&mut self) {
        self.turn_ends();
        self.hero(1, |w| match w {
            When::TurnEnd => Some(1),
            When::EveryEnd(n) => Some(n),
            _ => None,
        });
        let freezes = self.limit(|l| l.freezes);
        let rules = self.rules;
        let p = &mut *self.p;
        p.frozen |= freezes;
        p.fallen = p
            .board
            .iter()
            .flat_map(|u| &rules.get(u.id).script.fight)
            .filter(|f| f.cue == Cue::Dies)
            .flat_map(|f| &f.effects)
            .filter(|e| matches!(e, Effect::Fodder(..) | Effect::Gust(..)))
            .cloned()
            .collect()
    }
    /// Income, upkeep and the next shop.
    pub fn begin_turn(&mut self) {
        let rules = self.rules;
        let p = &mut *self.p;
        p.turn += 1;
        p.gold = (2 + p.turn).min(10) + p.gold_max + p.gold_next;
        p.gold_next = 0;
        match p.fight {
            Fight::Win => p.gold += p.bet.0,
            Fight::Tie => p.gold += p.bet.1,
            _ => {}
        }
        p.bet = (0, 0);
        p.strange = None;
        p.kept = p.frozen;
        p.passes = 0;
        p.powered = 0;
        p.second_used = 0;
        p.spells_now = 0;
        p.spent = 0;
        p.next_buy.clear();
        p.spells_bought = 0;
        p.bought = 0;
        p.health_refreshes = p
            .board
            .iter()
            .map(|u| rules.get(u.id).script.passive.health_refreshes)
            .sum();
        for u in p.power.iter_mut().chain(&mut p.second) {
            let off = rules.get(u.id).script.passive.cheaper_power;
            u.cost = (u.cost - off).max(0)
        }
        p.upgrade = p.upgrade.map(|n| (n - 1).max(0));
        p.frozen = false;
        p.tavern.retain(|t| !t.3);
        for u in p.board.iter_mut().chain(&mut p.hand) {
            u.kw &= !u.temp;
            u.temp = 0;
            u.used = false;
            u.hits = 0;
            u.age += 1;
            let bonus = std::mem::take(&mut u.if_won);
            if p.fight == Fight::Win {
                u.a += bonus.0;
                u.h += bonus.1
            }
        }
        self.unlock();
        let mut later = std::mem::take(&mut self.p.later);
        later.extend(self.p.each_turn.iter().cloned());
        self.run(&later, 0, None, 0, false);
        for uid in self.board_ids() {
            self.trigger(uid, When::TurnStart, None)
        }
        self.hero(1, |w| match w {
            When::TurnStart => Some(1),
            When::EveryStart(n) => Some(n),
            _ => None,
        });
        self.p.bank = self.p.gold;
        if self.visit() {
            return;
        }
        if self.p.kept {
            self.top_up()
        } else {
            self.restock()
        }
    }
    /// Counts down locked cards. A Lockbox turns into a Golden minion.
    fn unlock(&mut self) {
        let boxes = self.rules.id(LOCKBOX);
        for uid in self.p.hand.iter().map(|u| u.uid).collect::<Vec<_>>() {
            let Some(n) = self.p.hand.iter().position(|u| u.uid == uid) else {
                continue;
            };
            let u = &mut self.p.hand[n];
            if u.wait == 0 {
                continue;
            }
            u.wait -= 1;
            if u.wait > 0 {
                continue;
            }
            u.locked = false;
            if Some(u.id) == boxes {
                self.p.hand.remove(n);
                let mut options = self.options(
                    Draw::Minion {
                        filter: Filter::default(),
                        tier: Tier::Any,
                    },
                    None,
                    0,
                );
                options.retain(|id| self.rules.get(*id).tribes != 0);
                if let Some(id) = self.draw(&options, Place::Hand) {
                    self.give(self.rules.get(id).twin.unwrap_or(id))
                }
            }
        }
        self.triples()
    }
    /// A frozen shop keeps its cards and fills the empty slots.
    pub(super) fn top_up(&mut self) {
        let rules = self.rules;
        let have = self
            .p
            .shop
            .iter()
            .filter(|u| rules.get(u.id).minion())
            .count();
        let minions = self.options(
            Draw::Minion {
                filter: Filter::default(),
                tier: Tier::Any,
            },
            None,
            0,
        );
        for _ in have..self.shop_size() {
            self.offer(&minions)
        }
        let spells = self.p.shop.len()
            - self
                .p
                .shop
                .iter()
                .filter(|u| rules.get(u.id).minion())
                .count();
        for _ in spells..1 + self.extra_spells() {
            self.offer_spell()
        }
        self.reprice()
    }

    /// Applies everything that outlasts a fight. Call before `begin_turn`.
    pub fn bring_home(&mut self, spoils: &Spoils) {
        let rules = self.rules;
        // The fight answered which minions died.
        self.p.fallen.clear();
        let ids = self.board_ids();
        for (uid, k) in ids.iter().zip(&spoils.kept) {
            if let Some(u) = self.unit(*uid) {
                u.a += k.a;
                u.h += k.h;
                for (on, bit) in [
                    (k.taunt, TAUNT),
                    (k.shield, SHIELD),
                    (k.reborn, REBORN),
                    (k.windfury, WINDFURY),
                    (k.venomous, VENOMOUS),
                ] {
                    if on {
                        u.kw |= bit
                    }
                }
                u.n = k.script.or(u.n)
            }
        }
        add(&mut self.p.gems, spoils.gems);
        add(&mut self.p.deity, spoils.deity);
        for (tribe, a, h) in [
            ("BEAST", spoils.beasts, spoils.beasts),
            ("UNDEAD", spoils.undead, 0),
        ] {
            if (a, h) != (0, 0) {
                self.run(&[Effect::Aura(tribe_bit(tribe), a, h)], 0, None, 0, false)
            }
        }
        self.tally(Count::Automata, spoils.automata, 0);
        self.hero(spoils.deaths, |w| match w {
            When::Deaths(n) => Some(n),
            _ => None,
        });
        self.hero(spoils.attacks, |w| match w {
            When::Attacks(n) => Some(n),
            _ => None,
        });
        for m in &spoils.moments {
            if m.cue == Cue::Falls {
                self.tally(Count::Scribes, 1, 0);
                self.p.gifts.push(Effect::Tally(Count::Scribes, 1))
            }
            let Some(id) = rules.named(&m.name) else {
                continue;
            };
            let id = rules.get(id).twin.filter(|_| m.golden).unwrap_or(id);
            let uid = m.slot.and_then(|n| ids.get(n)).copied().unwrap_or(0);
            if m.cue == Cue::Fills {
                if let Some(u) = self.unit(uid) {
                    u.done = true
                }
                continue;
            }
            for f in &rules.get(id).script.fight {
                if f.cue != m.cue {
                    continue;
                }
                if f.mission > 0 {
                    let Some(u) = self.unit(uid) else { continue };
                    u.mission += 1;
                    if u.mission != f.mission {
                        continue;
                    }
                }
                self.run(&f.effects, uid, None, 0, false)
            }
        }
        self.triples()
    }
    /// Effects the partner sent over.
    pub fn accept(&mut self, gifts: &[Effect]) {
        self.run(gifts, 0, None, 0, false);
        self.triples()
    }

    // Lookups.

    pub(super) fn board_ids(&self) -> Vec<i32> {
        self.p.board.iter().map(|u| u.uid).collect()
    }
    pub(super) fn at(&self, uid: i32) -> Option<usize> {
        self.p.board.iter().position(|u| u.uid == uid)
    }
    pub(super) fn unit(&mut self, uid: i32) -> Option<&mut Unit> {
        let p = &mut *self.p;
        p.board
            .iter_mut()
            .chain(&mut p.hand)
            .chain(&mut p.shop)
            .find(|u| u.uid == uid)
    }
    fn tribes(&self, u: &Unit) -> u16 {
        self.rules.get(u.id).tribes
    }
    /// The target, or none if the card may not be aimed at it.
    fn aimed(&self, aim: &Aim, target: i32) -> i32 {
        let row = self.p.board.iter().map(|u| (u, true));
        let row = row.chain(self.p.shop.iter().map(|u| (u, false)));
        match row.into_iter().find(|x| x.0.uid == target) {
            Some((u, own))
                if !aim.in_hand && (!own && aim.friendly || !aim.fits(self.rules.get(u.id))) =>
            {
                0
            }
            _ => target,
        }
    }
    fn fits(&self, u: &Unit, f: &Filter) -> bool {
        let d = self.rules.get(u.id);
        d.minion() && accepts(f, d.tribes, u.kw, d.tier)
    }
    /// The best value of a passive among friendly minions.
    pub(super) fn passive(&self, f: impl Fn(&Passive) -> i32) -> i32 {
        self.p
            .board
            .iter()
            .map(|u| f(&self.rules.get(u.id).script.passive))
            .max()
            .unwrap_or(0)
    }
    pub(super) fn note_gaps(&mut self, id: Id) {
        let d = self.rules.get(id);
        self.gaps
            .extend(d.script.gaps.iter().map(|g| format!("{}: {g}", d.name)))
    }
    pub(super) fn make(&mut self, id: Id, place: Place) -> Unit {
        self.uid -= 1;
        let d = self.rules.get(id);
        let mut u = Unit {
            id,
            uid: self.uid,
            a: d.a,
            h: d.h,
            kw: d.kw,
            golden: d.golden,
            tier: (self.p.tier + 1).min(6),
            ..Default::default()
        };
        if let Some(x) = self.p.future.iter().find(|x| x.0 == id)
            && let Some(b) = d.spell_stats()
        {
            u.n = Some((b.0 + x.1, b.1 + x.2))
        }
        if d.minion() {
            let extra = self.p.aura(d.tribes);
            u.a += extra.0;
            u.h += extra.1
        }
        let grown = self.scaled(d);
        u.a += grown.0;
        u.h += grown.1;
        if d.script.passive.scales.is_some() && !self.p.counting {
            self.gaps.push(format!("{}: scaling stats", d.name))
        }
        if place == Place::Shop {
            u.cost = if d.minion() {
                self.minion_price()
            } else {
                d.cost
            };
            if d.minion() {
                let extra = self.p.in_tavern(d.tribes, d.kw, d.tier);
                u.a += extra.0;
                u.h += extra.1
            } else {
                u.cost = (u.cost - self.p.discount).max(0)
            }
        }
        u
    }
    /// What the game so far adds to a card such as Ancestral Automaton.
    fn scaled(&self, d: &CardDef) -> (i32, i32) {
        match d.script.passive.scales {
            Some((count, a, h)) if self.p.counting => {
                let n = self.p.counts[count as usize];
                (n * a, n * h)
            }
            _ => (0, 0),
        }
    }
    /// Raises a count and every card that feeds on it, except the one that caused it.
    pub fn tally(&mut self, count: Count, n: i32, cause: i32) {
        if !self.p.counting || n == 0 {
            return;
        }
        let p = &mut *self.p;
        p.counts[count as usize] += n;
        for u in p.board.iter_mut().chain(&mut p.hand).chain(&mut p.shop) {
            if u.uid != cause
                && let Some((c, a, h)) = self.rules.get(u.id).script.passive.scales
                && c == count
            {
                u.a += n * a;
                u.h += n * h
            }
        }
    }
    pub fn options(&self, draw: Draw, target: Option<&Unit>, mine: i32) -> Vec<Id> {
        let rules = self.rules;
        let allowed =
            |tribes: u16| self.p.tribes == 0 || tribes == 0 || tribes & self.p.tribes != 0;
        let tiers = |t: Tier| match t {
            Tier::Any => (1, self.p.tier),
            Tier::Is(n) => (n, n),
            Tier::From(n) => (n, 6),
            Tier::Mine => (self.p.tier, self.p.tier),
            Tier::Card => (mine, mine),
        };
        let minions = |f: Filter, t: Tier| -> Vec<Id> {
            let (lo, hi) = tiers(t);
            rules
                .pool(true)
                .filter(|(_, c)| {
                    (lo..=hi).contains(&c.tier)
                        && allowed(c.tribes)
                        && accepts(&f, c.tribes, c.kw, c.tier)
                })
                .map(|x| x.0)
                .collect()
        };
        let of = |tribe: u16| {
            minions(
                Filter {
                    tribe,
                    ..Default::default()
                },
                Tier::Any,
            )
        };
        match draw {
            Draw::Card(id) => vec![id],
            Draw::Minion { filter, tier } => minions(filter, tier),
            Draw::Spell { tier, cost } => {
                let (lo, hi) = tiers(tier);
                rules
                    .pool(false)
                    .filter(|(_, c)| {
                        (lo..=hi).contains(&c.tier) && cost.is_none_or(|n| n == c.cost)
                    })
                    .map(|x| x.0)
                    .collect()
            }
            Draw::SameType { other, tiers } => {
                let Some(t) = target else { return vec![] };
                let tribes = self.tribes(t);
                let same = |id: &Id| {
                    let c = rules.get(*id);
                    (if tribes == 0 {
                        c.tribes == 0
                    } else {
                        c.tribes & tribes != 0
                    }) && !(other && *id == t.id)
                };
                let from = match tiers {
                    (0, _) => minions(Filter::default(), Tier::Any),
                    (lo, hi) => (lo..=hi)
                        .flat_map(|n| minions(Filter::default(), Tier::Is(n)))
                        .collect(),
                };
                from.into_iter().filter(same).collect()
            }
            Draw::KeywordGem => ["Taunt", "DivineShield", "Reborn"]
                .iter()
                .filter_map(|k| rules.id(&format!("BG20_GEM_{k}")))
                .collect(),
            Draw::LastSpell => self.p.last_spell.into_iter().collect(),
            Draw::LowerTier => minions(
                Filter::default(),
                Tier::Is((self.p.removed_tier - 1).max(1)),
            ),
            Draw::CommonType => {
                let mut n = [0; TRIBES.len()];
                for u in &self.p.board {
                    for (i, v) in n.iter_mut().enumerate() {
                        *v += usize::from(self.tribes(u) & (1 << i) != 0)
                    }
                }
                let top = n.iter().copied().max().unwrap_or(0);
                let mask = n
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| top > 0 && **v == top)
                    .fold(0, |m, (i, _)| m | 1 << i);
                of(mask)
            }
            Draw::NewType => {
                let have = self.p.board.iter().fold(0, |m, u| m | self.tribes(u));
                of(((1 << TRIBES.len()) - 1) & !have)
            }
            Draw::PowerType => {
                let shown = self.p.power.as_ref().and_then(|u| u.n);
                shown.map_or(vec![], |n| of(1 << n.0))
            }
            Draw::StatSpell | Draw::DearSpell(_) => rules
                .pool(false)
                .filter(|(_, c)| c.tier <= self.p.tier)
                .filter(|(_, c)| match draw {
                    Draw::DearSpell(n) => c.cost >= n,
                    _ => c.spell_stats().is_some(),
                })
                .map(|x| x.0)
                .collect(),
            Draw::Timewarped { tier, cost, minion } => {
                let all = 0..rules.len() as Id;
                let known = |id: &Id| !self.p.counting || rules.warps.contains(id);
                all.filter(|id| {
                    let c = rules.get(*id);
                    (c.warp && !c.golden && c.tier == tier && c.cost == cost)
                        && (c.minion() || !minion)
                        && allowed(c.needs)
                })
                .filter(known)
                .collect()
            }
            Draw::Whatever(tier) => {
                let mut all = minions(Filter::default(), Tier::Is(tier));
                let spells = rules.pool(false).filter(|(_, c)| c.tier == tier);
                all.extend(spells.map(|x| x.0));
                all
            }
            Draw::Named(word) => rules
                .cards
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    if word == "Invocation" {
                        c.name.starts_with("Invocation of ")
                    } else if word == "Bounty" {
                        c.pool && c.name.ends_with(" Bounty")
                    } else {
                        c.minion() && c.name.ends_with(word) && c.twin.is_some() && !c.golden
                    }
                })
                .map(|(n, _)| n as Id)
                .collect(),
        }
    }

    // Gold and cards.

    fn spend(&mut self, n: i32) -> Done {
        if self.p.gold < n {
            return Err("Not enough Gold");
        }
        self.p.gold -= n;
        self.p.spent += n;
        self.count_down(n, |w| match w {
            When::Spent(n) => Some(n),
            _ => None,
        });
        self.hero(n, |w| match w {
            When::Spent(n) => Some(n),
            _ => None,
        });
        Ok(())
    }
    /// Advances "whenever you spend 5 Gold" style counters.
    fn count_down(&mut self, by: i32, every: impl Fn(When) -> Option<i32>) {
        // Something that happens every time needs no counter.
        for _ in 0..by {
            self.announce(None, |w| every(w) == Some(1))
        }
        for uid in self.board_ids() {
            self.count_for(uid, by, &every)
        }
    }
    /// The same for one minion, but only for counters above one.
    fn count_for(&mut self, uid: i32, by: i32, every: &impl Fn(When) -> Option<i32>) {
        let rules = self.rules;
        let Some(i) = self.at(uid) else { return };
        let id = self.p.board[i].id;
        for (w, e) in &rules.get(id).script.on {
            let Some(every) = every(*w).filter(|n| *n != 1) else {
                continue;
            };
            let once = matches!(
                w,
                When::Bought(_) | When::Collected(_) | When::Keywords(_) | When::SpellsOnMe(_)
            );
            let Some(start) = self.unit(uid).map(|u| u.n.map_or(every, |x| x.0)) else {
                return;
            };
            if once && start <= 0 {
                continue;
            }
            let mut left = start - by;
            if once && left <= 0 {
                // The reward may count for the mission as well.
                if let Some(u) = self.unit(uid) {
                    u.n = Some((0, u.n.map_or(0, |x| x.1)))
                }
            }
            while left <= 0 {
                self.run(e, uid, None, 0, false);
                if once {
                    break;
                }
                left += every
            }
            if let Some(u) = self.unit(uid) {
                u.n = Some((left, u.n.map_or(0, |x| x.1)))
            }
        }
    }
    fn extra_spells(&self) -> usize {
        self.p
            .board
            .iter()
            .map(|u| self.rules.get(u.id).script.passive.extra_spells)
            .sum()
    }
    fn offer_spell(&mut self) {
        let spells = self.options(
            Draw::Spell {
                tier: Tier::Any,
                cost: None,
            },
            None,
            0,
        );
        self.offer(&spells)
    }
    pub(super) fn give(&mut self, id: Id) {
        if self.p.hand.len() >= HAND {
            return;
        }
        let u = self.make(id, Place::Hand);
        if self.rules.get(id).kind == Kind::Power {
            self.p.power = Some(u);
            return;
        }
        self.receive(u)
    }
    /// A number no card of this player has.
    pub fn fresh_uid(&mut self) -> i32 {
        self.uid -= 1;
        self.uid
    }
    pub fn receive(&mut self, mut u: Unit) {
        if self.p.hand.len() >= HAND {
            return;
        }
        u.cost = 0;
        self.p.hand.push(u);
        for uid in self.board_ids() {
            self.trigger(uid, When::CardAdded, None)
        }
        self.count_down(1, |w| match w {
            When::Collected(n) => Some(n),
            _ => None,
        });
        self.triples()
    }
    pub(super) fn triples(&mut self) {
        let need = 3 - usize::from(self.limit(|l| l.pairs));
        loop {
            let ready = self.p.owned().find_map(|u| {
                let d = self.rules.get(u.id);
                (d.minion()
                    && !u.golden
                    && !u.locked
                    && d.twin.is_some()
                    && !d.script.passive.no_triple
                    && self
                        .p
                        .owned()
                        .filter(|x| x.id == u.id && !x.golden && !x.locked)
                        .count()
                        >= need)
                    .then_some(u.id)
            });
            let Some(id) = ready else { return };
            let base = self.rules.get(id);
            let mut aura = self.p.aura(base.tribes);
            let grown = self.scaled(base);
            add(&mut aura, grown);
            let mut gold = self.make(base.twin.unwrap(), Place::Hand);
            let mut left = need;
            for row in [&mut self.p.board, &mut self.p.hand] {
                row.retain(|u| {
                    let take = left > 0 && u.id == id && !u.golden && !u.locked;
                    if take {
                        left -= 1;
                        gold.a += u.a - base.a - aura.0;
                        gold.h += u.h - base.h - aura.1;
                        gold.kw |= u.kw;
                        // Everything attached to the three stays attached.
                        add(&mut gold.growth, u.growth);
                        add(&mut gold.if_won, u.if_won);
                        gold.rituals = gold.rituals.saturating_add(u.rituals);
                        gold.parts.extend(&u.parts)
                    }
                    !take
                })
            }
            gold.golden = true;
            self.p.hand.push(gold)
        }
    }

    // Actions.

    fn buy(&mut self, uid: i32) -> Done {
        let n = self
            .p
            .shop
            .iter()
            .position(|u| u.uid == uid)
            .ok_or("Not in the shop")?;
        let u = self.p.shop[n].clone();
        let d = self.rules.get(u.id);
        if self.p.hand.len() >= HAND && !d.script.passive.cast_when_bought {
            return Err("Hand is full");
        }
        let health = d.script.passive.costs_health;
        if !health && self.p.gold < u.cost {
            return Err("Not enough Gold");
        }
        // Paying can set off effects that change the shop.
        self.p.shop.remove(n);
        if health {
            self.hurt(u.cost)
        } else {
            self.spend(u.cost)?
        }
        if d.kind == Kind::TavernSpell && self.p.discount > 0 {
            let off = std::mem::take(&mut self.p.discount);
            let rules = self.rules;
            for s in &mut self.p.shop {
                let d = rules.get(s.id);
                if d.kind == Kind::TavernSpell {
                    s.cost = (s.cost + off).min(d.cost)
                }
            }
        }
        if d.kind == Kind::TavernSpell && self.extra_spells() > 0 {
            // "The Tavern always offers 1 extra Tavern spell."
            self.offer_spell()
        }
        if d.script.passive.cast_when_bought {
            self.note_gaps(u.id);
            self.cast(&u, 0);
            self.purchased(u.id, u.kw);
            return Ok(());
        }
        let (price, id, kw) = (u.cost, u.id, u.kw);
        let mut u = u;
        if d.minion() {
            for (a, h, by) in std::mem::take(&mut self.p.next_buy) {
                u.a = (u.a + a) * by;
                u.h = (u.h + h) * by
            }
        }
        self.subject = Some(u.clone());
        self.receive(u);
        self.purchased(id, kw);
        self.count_down(1, |w| match w {
            When::Bought(n) => Some(n),
            _ => None,
        });
        self.announce(None, |w| matches!(w, When::BoughtCheap(n) if price <= n));
        let tribes = d.tribes;
        self.announce(None, |w| matches!(w, When::Buys(t) if t & tribes != 0));
        Ok(())
    }
    fn play(&mut self, uid: i32, target: i32, at: usize) -> Done {
        let n = self
            .p
            .hand
            .iter()
            .position(|u| u.uid == uid)
            .ok_or("Not in hand")?;
        let u = self.p.hand[n].clone();
        if u.locked {
            return Err("Locked");
        }
        let d = self.rules.get(u.id);
        self.note_gaps(u.id);
        if !d.minion() {
            self.p.hand.remove(n);
            self.cast(&u, target);
            self.announce(None, |w| matches!(w, When::PlayedLow(n) if d.tier <= n));
            self.played = d.tier;
            self.announce(None, |w| match w {
                When::PlayedCard => true,
                When::PlayedHigh(n) => d.tier >= n,
                _ => false,
            });
            return Ok(());
        }
        if u.kw & MAGNETIC != 0
            && let Some(host) = at.checked_sub(1).and_then(|n| self.p.board.get(n))
        {
            let mut to = tribe_bit("MECHANICAL");
            if d.script.passive.magnetic_undead {
                to |= tribe_bit("UNDEAD")
            }
            let host = (self.tribes(host) & to != 0).then_some(host.uid);
            if let Some(host) = host
                && (self.p.counting || self.p.board.len() >= BOARD || self.chance.pick(2) == 0)
            {
                self.p.hand.remove(n);
                self.attach(&u, host);
                return Ok(());
            }
        }
        if self.p.board.len() >= BOARD {
            return Err("Board is full");
        }
        self.p.hand.remove(n);
        let spot = at.max(1).min(self.p.board.len() + 1) - 1;
        self.p.board.insert(spot, u.clone());
        self.filled();
        for _ in 0..d.script.passive.extra_spells {
            self.offer_spell()
        }
        if u.golden && !d.script.passive.always_golden {
            let coins = self.limit(|l| l.pairs);
            let reward = if coins {
                self.rules.named("Tavern Coin")
            } else {
                self.rules.id("TB_BaconShop_Triples_01")
            };
            if let Some(id) = reward {
                self.give(id)
            }
        }
        if !d.script.choose.is_empty() {
            let c = self.half(d.script.choose.len());
            let e = d.script.choose[c].clone();
            let target = self.aimed(&d.script.halves[c], target);
            self.run(&e, uid, Some(target), u.tier, false)
        }
        let target = self.aimed(&d.script.aim, target);
        let times = self.passive(|p| p.battlecries).max(1);
        for _ in 0..times {
            self.trigger(uid, When::Play, Some(target))
        }
        if d.kw & BATTLECRY != 0 {
            for _ in 0..times {
                self.cried()
            }
        }
        if d.script.per == Some(Per::Count(Count::Orchestras)) {
            self.tally(Count::Orchestras, 1, 0);
            self.p.gifts.push(Effect::Tally(Count::Orchestras, 1))
        }
        self.tally(Count::Goldens, i32::from(u.golden), 0);
        let tribes = d.tribes;
        self.arrived(uid, tribes);
        self.count_down(1, |w| match w {
            When::Plays(n, t) if t == ANY || t & tribes != 0 => Some(n),
            _ => None,
        });
        self.hero(1, |w| match w {
            When::Plays(n, t) if t == ANY || t & tribes != 0 => Some(n),
            _ => None,
        });
        self.announce(None, |w| matches!(w, When::PlayedLow(n) if d.tier <= n));
        for other in self.board_ids() {
            if other == uid {
                continue;
            }
            let Some(i) = self.at(other) else { continue };
            let id = self.p.board[i].id;
            let rules = self.rules;
            self.played = d.tier;
            for (w, e) in &rules.get(id).script.on {
                let hears = match w {
                    When::AfterPlay(t) | When::PlayOrMagnetize(t) => *t == ANY || t & tribes != 0,
                    When::PlayedPlain => tribes == 0,
                    When::PlayedCard => true,
                    When::PlayedHigh(n) => d.tier >= *n,
                    _ => false,
                };
                if hears {
                    self.run(e, other, Some(uid), 0, false)
                }
            }
        }
        for h in 0..self.p.hand.len() {
            let (id, me) = (self.p.hand[h].id, self.p.hand[h].uid);
            let rules = self.rules;
            for (w, e) in &rules.get(id).script.on {
                if let When::PlayedInHand(t) = w
                    && t & tribes != 0
                {
                    self.run(e, me, None, 0, false)
                }
            }
        }
        self.triples();
        Ok(())
    }
    fn half(&mut self, n: usize) -> usize {
        match self.choice {
            Some(c) if c < n => c,
            _ => self.chance.pick(n),
        }
    }
    /// Runs a trigger on every friendly minion that listens for it.
    pub(super) fn announce(&mut self, about: Option<i32>, when: impl Fn(When) -> bool) {
        let rules = self.rules;
        for uid in self.board_ids() {
            let Some(n) = self.at(uid) else { continue };
            let script = &rules.get(self.p.board[n].id).script;
            let mut heard: Vec<When> = script.on.iter().map(|x| x.0).collect();
            heard.retain(|w| when(*w));
            heard.dedup();
            for w in heard {
                self.trigger(uid, w, about)
            }
        }
    }
    /// A Battlecry has just run.
    fn cried(&mut self) {
        self.tally(Count::Battlecries, 1, 0);
        self.announce(None, |w| w == When::AfterBattlecry)
    }
    /// A minion reached the board, played or summoned.
    pub(super) fn arrived(&mut self, uid: i32, tribes: u16) {
        if let Some(n) = self.at(uid)
            && let Some((Count::Automata, ..)) =
                self.rules.get(self.p.board[n].id).script.passive.scales
        {
            self.tally(Count::Automata, 1, uid)
        }
        self.announce(
            Some(uid),
            |w| matches!(w, When::Summoned(t) if t == ANY || t & tribes != 0),
        )
    }
    /// Missions that wait for seven minions.
    pub(super) fn filled(&mut self) {
        if self.p.board.len() < BOARD {
            return;
        }
        for uid in self.board_ids() {
            let Some(n) = self.at(uid) else { continue };
            let u = &mut self.p.board[n];
            let mission = self.rules.get(u.id).script.effects(When::BoardFull);
            if mission.count() > 0 && !std::mem::replace(&mut u.done, true) {
                self.trigger(uid, When::BoardFull, None)
            }
        }
    }
    pub(super) fn attach(&mut self, u: &Unit, host: i32) {
        self.join(u, host);
        for other in self.board_ids().into_iter().filter(|o| *o != host) {
            let id = self.unit(other).map(|u| u.id);
            let more = id.map_or(0, |id| self.rules.get(id).script.passive.also_magnetic);
            for _ in 0..more {
                self.join(u, other)
            }
        }
    }
    fn join(&mut self, u: &Unit, host: i32) {
        self.buff(host, u.a, u.h, u.kw & BONUS, false);
        if let Some(h) = self.unit(host) {
            h.parts.push(u.id);
            h.parts.extend(&u.parts)
        }
        let rules = self.rules;
        for (w, e) in &rules.get(u.id).script.on {
            if *w == When::Attached {
                self.run(e, u.uid, Some(host), 0, false)
            }
        }
        self.announce(None, |w| w == When::AfterMagnetize);
        let tribes = self.rules.get(u.id).tribes;
        for other in self.board_ids() {
            let Some(i) = self.at(other) else { continue };
            let id = self.p.board[i].id;
            let rules = self.rules;
            for (w, e) in &rules.get(id).script.on {
                if let When::PlayOrMagnetize(t) = w
                    && t & tribes != 0
                {
                    self.run(e, other, Some(host), 0, false)
                }
            }
        }
    }
    pub(super) fn sell(&mut self, uid: i32) -> Done {
        let n = self.at(uid).ok_or("Not on the board")?;
        let u = self.p.board[n].clone();
        let d = self.rules.get(u.id);
        self.note_gaps(u.id);
        let price = if self.p.fight == Fight::Loss {
            d.script.passive.sell_after_loss.max(1)
        } else {
            1
        };
        let mut on: Vec<Effect> = d.script.effects(When::Sold).cloned().collect();
        self.own_numbers(&mut on, &u);
        if d.script.ripens {
            ripen(&mut on, &u)
        }
        self.sold = Some(u.clone());
        self.acting = Some(u.id);
        self.p.board.remove(n);
        self.p.gold += price;
        self.run(&on, uid, None, u.tier, false);
        for other in self.board_ids() {
            self.trigger(other, When::AfterSell, None)
        }
        self.count_down(1, |w| match w {
            When::Sells(n, t) if t & d.tribes != 0 => Some(n),
            When::SoldTier(n) if n == d.tier => Some(1),
            _ => None,
        });
        self.hero(1, |w| match w {
            When::AfterSell => Some(1),
            When::HeroSells(n) => Some(n),
            _ => None,
        });
        Ok(())
    }
    fn roll(&mut self) -> Done {
        if self.p.free > 0 {
            self.p.free -= 1
        } else if self.p.health_refreshes > 0 {
            self.p.health_refreshes -= 1;
            self.hurt(self.p.refresh_cost)
        } else {
            self.spend(self.p.refresh_cost)?
        }
        self.restock();
        self.serve();
        self.hero(1, |w| (w == When::Refreshed).then_some(1));
        self.count_down(1, |w| match w {
            When::Refreshed => Some(1),
            When::Refreshes(n) => Some(n),
            _ => None,
        });
        Ok(())
    }
    pub(super) fn restock(&mut self) {
        self.gaps.extend(self.p.strange.clone());
        self.p.frozen = false;
        self.p.shop.clear();
        let minions = self.options(
            Draw::Minion {
                filter: Filter::default(),
                tier: Tier::Any,
            },
            None,
            0,
        );
        for _ in 0..self.shop_size() {
            self.offer(&minions)
        }
        for _ in 0..1 + self.extra_spells() {
            self.offer_spell()
        }
        self.hero(1, |w| (w == When::Restocked).then_some(1));
        self.announce(None, |w| w == When::Restocked);
        self.reprice()
    }
    /// Minions in a new shop.
    fn shop_size(&self) -> usize {
        if self.p.full_shop {
            return BOARD - (1 + self.extra_spells()).min(BOARD);
        }
        let fewer = self.limits().map_or(0, |l| l.fewer_minions);
        SHOP_MINIONS[self.p.tier.clamp(0, 7) as usize] - fewer
    }
    /// Buffs that hit a random minion in every new shop.
    fn blow(&mut self) {
        for (a, h) in self.p.gusts.clone() {
            let from: Vec<i32> = self
                .p
                .shop
                .iter()
                .filter(|u| self.rules.get(u.id).minion())
                .map(|u| u.uid)
                .collect();
            if !from.is_empty() {
                let t = from[self.chance.pick(from.len())];
                self.buff(t, a, h, 0, false)
            }
        }
    }
    /// Serves the Fodder waiting for this refresh.
    pub(super) fn serve(&mut self) {
        // The shop cannot tell which minions died in the last fight.
        for e in std::mem::take(&mut self.p.fallen) {
            if self.chance.pick(2) == 1 {
                self.run(&[e], 0, None, 0, false)
            }
        }
        if !self.p.fodder.is_empty() {
            let n = self.p.fodder.remove(0);
            self.feed(n)
        }
        self.blow();
        for e in self.p.each_refresh.clone() {
            self.run(&[e], 0, None, 0, false)
        }
    }
    fn wait(&mut self, n: i32, turns: i32) {
        for i in 0..turns as usize {
            match self.p.fodder.get_mut(i) {
                Some(v) => *v += n,
                None => self.p.fodder.push(n),
            }
        }
    }
    /// Fodder feeds itself to a Demon and its slot is refilled.
    fn feed(&mut self, n: i32) {
        let Some(id) = self.rules.named("Demon Fodder") else {
            return;
        };
        let demon = Filter {
            tribe: tribe_bit("DEMON"),
            ..Default::default()
        };
        for _ in 0..n {
            let mut food = self.make(id, Place::Shop);
            let d = self.rules.get(id);
            let extra = self.p.in_tavern(d.tribes, d.kw, d.tier);
            let aura = self.p.aura(d.tribes);
            food.a = d.a + aura.0 + extra.0;
            food.h = d.h + aura.1 + extra.1;
            match self.targets(Who::Random(1, demon), 0, None).first() {
                Some(t) => self.fed(*t, &food),
                None => {
                    self.p.shop.pop();
                    self.p.shop.push(food)
                }
            }
        }
    }
    pub(super) fn offer(&mut self, options: &[Id]) {
        if self.p.shop.len() >= BOARD {
            return;
        }
        if let Some(id) = self.chance.card(options, Place::Shop) {
            let u = self.make(id, Place::Shop);
            self.p.shop.push(u)
        }
    }
    fn level(&mut self) -> Done {
        let cost = self.p.upgrade.ok_or("Highest tier")?;
        self.spend(cost)?;
        self.p.tier += 1;
        self.p.upgrade = match UPGRADE[self.p.tier.clamp(0, 7) as usize] {
            0 => None,
            n => {
                let extra = self.limits().map_or(0, |l| l.upgrade_extra);
                Some((n + extra - self.p.rebate).max(0))
            }
        };
        self.hero(1, |w| (w == When::Levels).then_some(1));
        Ok(())
    }
    pub(super) fn power(&mut self, target: i32) -> Done {
        let u = self.p.power.clone().ok_or("No Hero Power")?;
        let d = self.rules.get(u.id);
        // A recorded use was legal, whatever the recording leaves out.
        if self.p.counting && !power::targets(self.rules, self.p).contains(&target) {
            return Err("Not a use of this Hero Power");
        }
        self.spend(u.cost)?;
        self.note_gaps(u.id);
        self.used_power();
        let mut aim = Some(target);
        if self.p.counting && d.script.discards {
            self.discard(target)?;
            aim = None
        }
        let e: Vec<Effect> = d.script.effects(When::Play).cloned().collect();
        self.run(&e, u.uid, aim, u.tier, false);
        self.triples();
        Ok(())
    }
    fn activate(&mut self, uid: i32, target: i32) -> Done {
        let n = self.at(uid).ok_or("Not on the board")?;
        let id = self.p.board[n].id;
        let script = &self.rules.get(id).script;
        if self.p.board[n].used {
            return Err("Already activated");
        }
        self.note_gaps(id);
        let Some(cost) = script.activation() else {
            self.gaps
                .push(format!("{}: Activate", self.rules.get(id).name));
            return Ok(());
        };
        self.spend(cost)?;
        // An effect of its own may make it ready again.
        if let Some(u) = self.unit(uid) {
            u.used = true
        }
        let mut aim = Some(self.aimed(&script.aim, target));
        self.p.discarded = 0;
        if script.discards {
            self.discard(target)?;
            aim = None
        }
        self.trigger(uid, When::Activate(cost), aim);
        self.triples();
        Ok(())
    }
    pub(super) fn discard(&mut self, uid: i32) -> Done {
        let n = self
            .p
            .hand
            .iter()
            .position(|u| u.uid == uid)
            .ok_or("Nothing to discard")?;
        let u = self.p.hand.remove(n);
        self.spot = n;
        self.note_gaps(u.id);
        self.p.discarded += 1;
        self.tally(Count::Discards, 1, 0);
        let mut own: Vec<Effect> = self
            .rules
            .get(u.id)
            .script
            .effects(When::Discarded)
            .cloned()
            .collect();
        self.own_numbers(&mut own, &u);
        self.acting = Some(u.id);
        self.run(&own, u.uid, None, 0, false);
        self.subject = Some(u);
        for other in self.board_ids() {
            self.trigger(other, When::AfterDiscard, None)
        }
        Ok(())
    }
    fn shift(&mut self, uid: i32, at: usize) -> Done {
        let n = self.at(uid).ok_or("Not on the board")?;
        let u = self.p.board.remove(n);
        let spot = at.max(1).min(self.p.board.len() + 1) - 1;
        self.p.board.insert(spot, u);
        Ok(())
    }
    fn pass(&mut self, uid: i32) -> Done {
        let n = self
            .p
            .hand
            .iter()
            .position(|u| u.uid == uid)
            .ok_or("Not in hand")?;
        let free = self.passive(|p| p.free_passes);
        let paid = self.p.passes >= free;
        if paid && self.p.gold < 1 {
            return Err("Not enough Gold");
        }
        self.p.hand.remove(n);
        if paid {
            self.spend(1)?
        }
        self.p.passes += 1;
        self.tally(Count::Passes, 1, 0);
        for uid in self.board_ids() {
            if self.p.passes == 1 {
                self.trigger(uid, When::FirstPass, None)
            }
            self.trigger(uid, When::AfterPass, None)
        }
        Ok(())
    }
    fn choose(&mut self, uid: i32) -> Done {
        let n = self
            .p
            .choices
            .iter()
            .position(|u| u.uid == uid)
            .ok_or("Not offered")?;
        let mut u = self.p.choices[n].clone();
        // Only the Timewarped Tavern sells its choices.
        if self.p.warp {
            return self.warp(n);
        }
        let others = std::mem::take(&mut self.p.choices);
        let d = self.rules.get(u.id);
        let tier = d.tier;
        if d.kind == Kind::Power {
            self.swap_power(u);
            self.p.pending = Pending::None;
            self.browse();
            return Ok(());
        }
        u.kw |= std::mem::take(&mut self.p.with_kw);
        match std::mem::take(&mut self.p.pending) {
            Pending::ToHand | Pending::None => self.receive(u),
            Pending::Locked(turns) => {
                let mut u = u;
                u.locked = true;
                u.wait = turns;
                self.receive(u)
            }
            Pending::Bill => {
                self.receive(u);
                self.hurt(tier)
            }
            Pending::Share => {
                let rest = others.iter().filter(|o| o.uid != uid);
                let gifts = rest.map(|o| Effect::Get(Draw::Card(o.id), 1));
                self.p.gifts.extend(gifts);
                self.receive(u)
            }
            Pending::Attach(host) => self.attach(&u, host),
            Pending::Promise => self.p.promised = Some(u.id),
            Pending::Into(t, a, h) => {
                if let Some(x) = self.unit(t) {
                    x.id = u.id;
                    x.kw = u.kw;
                    x.golden = u.golden;
                    (x.a, x.h) = (a, h)
                }
            }
        }
        self.announce(None, |w| w == When::AfterDiscover);
        self.browse();
        Ok(())
    }

    // Effects.

    fn hurt(&mut self, n: i32) {
        let armor = self.p.armor.min(n);
        self.p.armor -= armor;
        self.p.hp -= n - armor;
        self.tally(Count::Damage, n, 0);
        if n > 0 {
            self.rewound = false;
            for uid in self.board_ids() {
                self.trigger(uid, When::HeroHurt, Some(n))
            }
        }
    }
    pub(super) fn cast(&mut self, u: &Unit, target: i32) {
        let d = self.rules.get(u.id);
        let mut e: Vec<Effect> = d.script.effects(When::Play).cloned().collect();
        let mut aim = &d.script.aim;
        if !d.script.choose.is_empty() {
            let c = self.half(d.script.choose.len());
            e = d.script.choose[c].clone();
            aim = &d.script.halves[c]
        }
        let target = self.aimed(aim, target);
        let friendly = self.at(target).is_some();
        let mut times = if friendly {
            self.passive(|p| p.spells).max(1)
        } else {
            1
        };
        if rare::bounty(&d.name) {
            times *= self.passive(|p| p.bounties).max(1)
        }
        if d.script.ripens {
            ripen(&mut e, u)
        }
        let extra = match d.kind {
            Kind::TavernSpell => {
                let p = self.p.power(self.rules);
                (p.0 + u.bonus.0, p.1 + u.bonus.1)
            }
            _ if d.key.starts_with("BG20_GEM") => (self.p.gems.0 - 1, self.p.gems.1 - 1),
            _ => (0, 0),
        };
        strengthen(&mut e, extra);
        for _ in 0..times {
            if let Some(n) = self.at(target) {
                self.trigger(target, When::SpellOnMe, None);
                self.count_for(target, 1, &|w| match w {
                    When::SpellsOnMe(n) => Some(n),
                    _ => None,
                });
                let tribes = self.tribes(&self.p.board[n.min(self.p.board.len() - 1)]);
                self.announce(None, |w| matches!(w, When::SpellOn(t) if t & tribes != 0))
            }
            self.run(&e, u.uid, Some(target), u.tier, true);
            if friendly {
                if d.key.starts_with("BG20_GEM") {
                    self.trigger(target, When::GemOnMe, None)
                }
                self.trigger(target, When::AfterSpellOnMe, None)
            }
            if d.kind == Kind::TavernSpell {
                self.p.last_spell = Some(u.id);
                self.p.spells_now += 1;
                for uid in self.board_ids() {
                    self.trigger(uid, When::AfterSpell, None)
                }
                self.count_down(1, |w| match w {
                    When::Spells(n) => Some(n),
                    _ => None,
                })
            }
            self.announce(None, |w| w == When::AfterAnySpell)
        }
        self.triples()
    }
    pub(super) fn trigger(&mut self, uid: i32, when: When, about: Option<i32>) {
        let Some(n) = self.at(uid) else { return };
        let u = &self.p.board[n];
        let (id, tier, now) = (u.id, u.tier, u.n);
        let parts = u.parts.clone();
        let rules = self.rules;
        let script = &rules.get(id).script;
        let old = u.clone();
        if script.per_turn > 0 && !matches!(when, When::Play | When::Sold) {
            let hears = script.on.iter().any(|x| x.0 == when);
            if hears && old.hits >= script.per_turn {
                return;
            }
            self.p.board[n].hits += i32::from(hears)
        }
        let more = script.per.map(|p| self.scale(p));
        if more.is_some() && !self.p.counting {
            self.gaps
                .push(format!("{}: scaling stats", rules.get(id).name))
        }
        let keywords = if script.per_keyword {
            self.warband_keywords()
        } else {
            0
        };
        for (w, e) in &script.on {
            if *w != when {
                continue;
            }
            let mut e = e.clone();
            if script.ripens {
                ripen(&mut e, &old)
            }
            for x in &mut e {
                match x {
                    Effect::Buff { a, h, .. } if more.is_some() => {
                        *a *= more.unwrap_or(1);
                        *h *= more.unwrap_or(1)
                    }
                    Effect::Buff { a, h, .. } | Effect::Aura(_, a, h) | Effect::EachType(a, h)
                        if script.improves =>
                    {
                        if let Some(n) = now {
                            (*a, *h) = n
                        }
                    }
                    Effect::Gems(_, n) if script.per_keyword => {
                        *n = now.map_or(*n * (1 + keywords), |x| x.0 as usize)
                    }
                    _ => {}
                }
            }
            self.run(&e, uid, about, tier, false)
        }
        // Magnetized minions keep their turn effects.
        if matches!(when, When::TurnEnd | When::TurnStart) {
            for id in parts {
                for (w, e) in &rules.get(id).script.on {
                    if *w == when {
                        self.run(e, uid, about, tier, false)
                    }
                }
            }
        }
    }
    /// Copies of a card that improves print their current numbers.
    fn own_numbers(&self, effects: &mut [Effect], u: &Unit) {
        let grows = effects.contains(&Effect::ImproveFuture);
        for x in effects {
            if let (Effect::Buff { a, h, .. }, Some(n), true) = (x, u.n, grows) {
                (*a, *h) = n
            }
        }
    }
    fn warband_keywords(&self) -> usize {
        let all = self.p.board.iter().fold(0, |m, u| m | u.kw & BONUS);
        all.count_ones() as usize
    }
    pub(super) fn targets(&mut self, who: Who, me: i32, about: Option<i32>) -> Vec<i32> {
        let list = |e: &Self, f: &Filter, skip: Option<i32>| -> Vec<i32> {
            e.p.board
                .iter()
                .filter(|u| Some(u.uid) != skip && e.fits(u, f))
                .map(|u| u.uid)
                .collect()
        };
        match who {
            Who::Me => vec![me],
            Who::Target | Who::It => about.filter(|n| *n != 0).into_iter().collect(),
            Who::All(f) => list(self, &f, None),
            Who::Others(f) => list(self, &f, Some(me)),
            Who::Healthiest => {
                let top = self.p.board.iter().map(|u| u.h).max();
                let from: Vec<i32> = self
                    .p
                    .board
                    .iter()
                    .filter(|u| Some(u.h) == top)
                    .map(|u| u.uid)
                    .collect();
                if from.is_empty() {
                    return from;
                }
                vec![from[self.chance.pick(from.len())]]
            }
            Who::Ends => {
                let ids = self.board_ids();
                let mut out: Vec<i32> =
                    ids.first().into_iter().chain(ids.last()).copied().collect();
                out.dedup();
                out
            }
            Who::Leftmost(n, f) => list(self, &f, None).into_iter().take(n).collect(),
            Who::Golden => {
                let gold = self.p.board.iter().filter(|u| u.golden);
                gold.map(|u| u.uid).collect()
            }
            Who::Everywhere(f) => {
                let hand = self.p.hand.iter().filter(|u| self.fits(u, &f));
                let hand: Vec<i32> = hand.map(|u| u.uid).collect();
                [list(self, &f, None), hand].concat()
            }
            Who::FirstInHand | Who::InHand => {
                let hand = self.p.hand.iter().filter(|u| self.rules.get(u.id).minion());
                let hand: Vec<i32> = hand.map(|u| u.uid).collect();
                match hand.len() {
                    0 => hand,
                    _ if who == Who::FirstInHand => vec![hand[0]],
                    n => vec![hand[self.chance.pick(n)]],
                }
            }
            Who::Adjacent(f) => {
                let Some(n) = self.at(me) else { return vec![] };
                [n.checked_sub(1), Some(n + 1)]
                    .into_iter()
                    .flatten()
                    .filter_map(|i| self.p.board.get(i))
                    .filter(|u| self.fits(u, &f))
                    .map(|u| u.uid)
                    .collect()
            }
            Who::Random(n, f) | Who::RandomOther(n, f) => {
                let skip = matches!(who, Who::RandomOther(..)).then_some(me);
                let mut from = list(self, &f, skip);
                let mut out = vec![];
                while out.len() < n && !from.is_empty() {
                    let i = self.chance.pick(from.len());
                    out.push(from.remove(i))
                }
                out
            }
        }
    }
    pub(super) fn run(
        &mut self,
        effects: &[Effect],
        me: i32,
        about: Option<i32>,
        tier: i32,
        spell: bool,
    ) {
        if self.depth > 8 {
            return;
        }
        self.depth += 1;
        let before = about.and_then(|t| self.unit(t).map(|u| u.kw)).unwrap_or(0);
        for e in effects {
            self.effect(e, me, about, tier, before, spell)
        }
        self.depth -= 1
    }
    pub(super) fn effect(
        &mut self,
        e: &Effect,
        me: i32,
        about: Option<i32>,
        tier: i32,
        before: u16,
        spell: bool,
    ) {
        let rules = self.rules;
        match e {
            Effect::Buff {
                who,
                a,
                h,
                kw,
                until_next,
            } => {
                for uid in self.targets(*who, me, about) {
                    self.buff(uid, *a, *h, *kw, *until_next)
                }
            }
            Effect::IfTribe {
                tribe,
                kw,
                until_next,
            } => {
                if let Some(t) = about
                    && let Some(id) = self.unit(t).map(|u| u.id)
                    && rules.get(id).tribes & tribe != 0
                {
                    self.buff(t, 0, 0, *kw, *until_next)
                }
            }
            Effect::Toggle(kw) => {
                if before & kw != 0
                    && let Some(u) = about.and_then(|t| self.unit(t))
                {
                    u.kw &= !kw
                }
            }
            Effect::DoubleStats => {
                if let Some(u) = about.and_then(|t| self.unit(t)) {
                    u.a *= 2;
                    u.h *= 2
                }
            }
            Effect::Get(draw, n) => {
                let target = about.and_then(|t| self.unit(t).cloned());
                let options = self.options(*draw, target.as_ref(), tier);
                for _ in 0..*n {
                    if self.p.hand.len() < HAND
                        && let Some(id) = self.draw(&options, Place::Hand)
                    {
                        self.give(id)
                    }
                }
            }
            Effect::Discover(draw) => {
                let target = about.and_then(|t| self.unit(t).cloned());
                let mut options = self.options(*draw, target.as_ref(), tier);
                self.p.choices.clear();
                for _ in 0..3 {
                    if let Some(id) = self.draw(&options, Place::Choices) {
                        options.retain(|x| *x != id);
                        let u = self.make(id, Place::Choices);
                        self.p.choices.push(u)
                    }
                }
                self.p.pending = Pending::ToHand
            }
            Effect::Gold(n) => self.p.gold += n,
            Effect::GoldNext(n) => self.p.gold_next += n,
            Effect::MaxGold(n) => self.p.gold_max += n,
            Effect::FreeRefresh(n) => self.p.free += n,
            Effect::SpellPower(a, h) => add(&mut self.p.spell_power, (*a, *h)),
            Effect::GemPower(a, h) => add(&mut self.p.gems, (*a, *h)),
            Effect::Aura(tribe, a, h) => {
                for (n, v) in self.p.auras.iter_mut().enumerate() {
                    if tribe & (1 << n) != 0 {
                        add(v, (*a, *h))
                    }
                }
                let p = &mut *self.p;
                for u in p.board.iter_mut().chain(&mut p.hand).chain(&mut p.shop) {
                    let d = rules.get(u.id);
                    if d.minion() && d.tribes & tribe != 0 {
                        u.a += a;
                        u.h += h
                    }
                }
            }
            Effect::Tavern {
                filter,
                a,
                h,
                turn_only,
            } => self.tavern(*filter, *a, *h, *turn_only),
            Effect::TavernSameType(a, h) => {
                if let Some(id) = about.and_then(|t| self.unit(t)).map(|u| u.id) {
                    let tribe = rules.get(id).tribes;
                    if tribe != 0 {
                        self.tavern(
                            Filter {
                                tribe,
                                ..Default::default()
                            },
                            *a,
                            *h,
                            false,
                        )
                    }
                }
            }
            Effect::ShareType(a, h) => {
                if let Some(id) = about.and_then(|t| self.unit(t)).map(|u| u.id) {
                    let tribe = rules.get(id).tribes;
                    let shop = self.p.shop.iter().filter(|u| rules.get(u.id).minion());
                    let all: Vec<i32> = self.p.board.iter().chain(shop).map(|u| u.uid).collect();
                    for uid in all {
                        let shares = self
                            .unit(uid)
                            .is_some_and(|u| rules.get(u.id).tribes & tribe != 0);
                        if shares || Some(uid) == about {
                            self.buff(uid, *a, *h, 0, false)
                        }
                    }
                }
            }
            Effect::Armor(n) => self.p.armor = *n,
            Effect::Hurt(n) => self.hurt(*n),
            Effect::SpellDiscount(n) => {
                self.p.discount += n;
                for u in &mut self.p.shop {
                    if rules.get(u.id).kind == Kind::TavernSpell {
                        u.cost = (u.cost - n).max(0)
                    }
                }
            }
            Effect::Gems(who, n) => {
                let (a, h) = self.p.gems;
                for uid in self.targets(*who, me, about) {
                    for _ in 0..*n {
                        self.buff(uid, a, h, 0, false);
                        self.trigger(uid, When::GemOnMe, None)
                    }
                }
            }
            Effect::Cast(id, who, times) => {
                self.note_gaps(*id);
                let aims = match who {
                    Who::Me => vec![0],
                    _ => self.targets(*who, me, about),
                };
                for t in aims {
                    for _ in 0..*times {
                        let u = self.make(*id, Place::Hand);
                        self.cast(&u, t)
                    }
                }
            }
            Effect::Summon(id, n) => {
                for _ in 0..*n {
                    if self.p.board.len() >= BOARD {
                        let tribes = rules.get(*id).tribes;
                        self.announce(None, |w| match w {
                            When::Excess => true,
                            When::ExcessOf(t) => t & tribes != 0,
                            _ => false,
                        });
                        continue;
                    }
                    let u = self.make(*id, Place::Board);
                    let new = u.uid;
                    let spot = self.at(me).map_or(self.p.board.len(), |n| n + 1);
                    self.p.board.insert(spot, u);
                    self.filled();
                    self.arrived(new, rules.get(*id).tribes)
                }
                self.triples()
            }
            Effect::Repeat(by, inner) => {
                let n = match by {
                    By::OwnKeywords => self
                        .unit(me)
                        .map_or(0, |u| (u.kw & BONUS).count_ones() as usize),
                    By::WarbandKeywords => {
                        // Four recorded turns with three or four keywords all
                        // had one round more than the text says.
                        let name = self.unit(me).map(|u| &rules.get(u.id).name);
                        let more = name.is_some_and(|n| n == "Wave Watcher");
                        self.warband_keywords() + usize::from(more)
                    }
                    By::Turns => self.p.turn.max(0) as usize,
                    By::Golden => self.p.board.iter().filter(|u| u.golden).count(),
                    By::Types => self.friendly_types(),
                    By::Target(t) => {
                        let id = about.and_then(|x| self.unit(x)).map(|u| u.id);
                        usize::from(id.is_some_and(|id| rules.get(id).tribes & t != 0))
                    }
                    By::Friendly(f) => self.p.board.iter().filter(|u| self.fits(u, f)).count(),
                };
                for _ in 0..n {
                    self.run(inner, me, about, tier, spell)
                }
            }
            Effect::Growth(who, a, h) => {
                for uid in self.targets(*who, me, about) {
                    if let Some(u) = self.unit(uid) {
                        add(&mut u.growth, (*a, *h))
                    }
                }
            }
            Effect::Ritual => {
                if let Some(u) = about.and_then(|t| self.unit(t)) {
                    u.rituals = u.rituals.saturating_add(1)
                }
            }
            Effect::Battlecry => {
                if let Some(t) = about.filter(|t| self.at(*t).is_some()) {
                    if let Some(u) = self.unit(t).map(|u| u.id) {
                        self.note_gaps(u)
                    }
                    // A Battlecry triggered this way picks its own target.
                    let times = self.passive(|p| p.battlecries).max(1);
                    for _ in 0..times {
                        self.trigger(t, When::Play, None);
                        self.cried()
                    }
                }
            }
            Effect::Battlecries(who) => {
                for t in self.targets(*who, me, about) {
                    if self
                        .unit(t)
                        .is_some_and(|u| rules.get(u.id).kw & BATTLECRY != 0)
                    {
                        self.effect(&Effect::Battlecry, me, Some(t), tier, 0, false)
                    }
                }
            }
            Effect::Tally(count, n) => self.tally(*count, *n, 0),
            Effect::Trick(t) => self.trick(t, about),
            Effect::Extra(x) => self.extra(x, me, about, tier),
            Effect::Rare(x) => self.rare(x, me, about, tier),
            Effect::Mate(inner) => self.p.gifts.extend(inner.iter().cloned()),
            Effect::CheaperUpgrade(n) => self.p.upgrade = self.p.upgrade.map(|x| (x - n).max(0)),
            Effect::Gust(a, h) => self.p.gusts.push((*a, *h)),
            Effect::Lockbox(sooner) => {
                let Some(id) = rules.id(LOCKBOX) else { return };
                if let Some(u) = self.p.hand.iter_mut().find(|u| u.id == id) {
                    u.wait = (u.wait - sooner).max(1)
                } else if self.p.hand.len() < HAND {
                    let mut u = self.make(id, Place::Hand);
                    u.locked = true;
                    u.wait = 5;
                    self.receive(u)
                }
            }
            Effect::RandomKeyword { who, n, until_next } => {
                for t in self.targets(*who, me, about) {
                    for _ in 0..*n {
                        let have = self.unit(t).map_or(BONUS, |u| u.kw);
                        let free: Vec<u16> = [TAUNT, SHIELD, REBORN, WINDFURY, VENOMOUS]
                            .into_iter()
                            .filter(|k| have & k == 0)
                            .collect();
                        if !free.is_empty() {
                            let kw = free[self.chance.pick(free.len())];
                            self.buff(t, 0, 0, kw, *until_next)
                        }
                    }
                }
            }
            Effect::ShareStats(who) => {
                let Some((a, h)) = self.unit(me).map(|u| (u.a, u.h)) else {
                    return;
                };
                for t in self.targets(*who, me, about) {
                    self.buff(t, a, h, 0, false)
                }
            }
            Effect::GoldenInTavern => {
                let from: Vec<i32> = self
                    .p
                    .shop
                    .iter()
                    .filter(|u| rules.get(u.id).minion() && !u.golden)
                    .map(|u| u.uid)
                    .collect();
                if !from.is_empty() {
                    let t = from[self.chance.pick(from.len())];
                    self.effect(&Effect::Golden, me, Some(t), tier, 0, false)
                }
            }
            Effect::FixStats(a, h) => {
                if let Some(u) = about.and_then(|t| self.unit(t)) {
                    (u.a, u.h) = (*a, *h)
                }
            }
            Effect::IfAnother(tribe, inner) => {
                let other = self
                    .p
                    .board
                    .iter()
                    .any(|u| u.uid != me && rules.get(u.id).tribes & tribe != 0);
                if other {
                    self.run(inner, me, about, tier, spell)
                }
            }
            Effect::NextTurn(inner) => self.p.later.extend(inner.iter().cloned()),
            Effect::Remove => {
                if let Some(n) = about.and_then(|t| self.at(t)) {
                    let u = self.p.board.remove(n);
                    self.p.removed_tier = rules.get(u.id).tier
                }
            }
            Effect::SellAbsorb(by) => {
                if let Some(n) = about.and_then(|t| self.at(t)) {
                    let u = self.p.board[n].clone();
                    let _ = self.sell(u.uid);
                    self.buff(me, u.a * by, u.h * by, u.kw & BONUS, false)
                }
            }
            Effect::DiscardAll => {
                while let Some(uid) = self.p.hand.first().map(|u| u.uid) {
                    let _ = self.discard(uid);
                }
            }
            Effect::PerDiscard(inner) => {
                for _ in 0..self.p.discarded {
                    self.run(inner, me, about, tier, spell)
                }
            }
            // Damage can only be taken back once.
            Effect::Rewind => {
                if !std::mem::replace(&mut self.rewound, true) {
                    self.p.armor += about.unwrap_or(0)
                }
            }
            Effect::Improve => {
                let base = rules
                    .get(self.at(me).map_or(0, |n| self.p.board[n].id))
                    .spell_stats();
                if let Some(u) = self.unit(me)
                    && let Some(b) = base
                {
                    let n = u.n.unwrap_or(b);
                    u.n = Some((n.0 + b.0, n.1 + b.1))
                }
            }
            Effect::ConsumeBest => {
                let best = (0..self.p.shop.len())
                    .filter(|n| rules.get(self.p.shop[*n].id).minion())
                    .max_by_key(|n| (self.p.shop[*n].h, std::cmp::Reverse(*n)));
                if let Some(n) = best {
                    self.eat(me, n)
                }
            }
            Effect::OtherConsumes => {
                let demon = Filter {
                    tribe: tribe_bit("DEMON"),
                    ..Default::default()
                };
                for t in self.targets(Who::RandomOther(1, demon), me, None) {
                    self.consume(t)
                }
            }
            Effect::BoostSpell(a, h) => {
                if let Some(u) = about.and_then(|t| self.unit(t)) {
                    add(&mut u.bonus, (*a, *h))
                }
            }
            Effect::Imprison => {
                if let Some(n) = self
                    .p
                    .shop
                    .iter()
                    .position(|u| Some(u.uid) == about)
                    .filter(|_| self.p.hand.len() < HAND)
                {
                    let mut u = self.p.shop.remove(n);
                    u.locked = true;
                    self.receive(u)
                }
            }
            Effect::LockIn(n) => {
                if self.p.pending == Pending::ToHand {
                    self.p.pending = Pending::Locked(*n)
                } else if let Some(u) = self.p.hand.last_mut()
                    && u.locked
                    && u.wait == 0
                {
                    u.wait = *n
                }
            }
            Effect::TurnInto(n) => {
                let Some(t) = about else { return };
                let draw = Draw::Minion {
                    filter: Filter::default(),
                    tier: Tier::Is(*n),
                };
                self.effect(&Effect::Discover(draw), me, None, tier, 0, false);
                self.p.pending = Pending::Into(t, 0, 0)
            }
            Effect::SetStats(a, h) => {
                if let Pending::Into(t, ..) = self.p.pending {
                    self.p.pending = Pending::Into(t, *a, *h)
                }
            }
            Effect::SecondPower(id) => self.take_second(*id),
            Effect::DoubleStolenHealth => {
                if let Some(u) = self.p.hand.last_mut() {
                    u.h *= 2
                }
            }
            Effect::WinBuff(a, h) => {
                if let Some(u) = about.and_then(|t| self.unit(t)) {
                    add(&mut u.if_won, (*a, *h))
                }
            }
            Effect::Strange => {
                self.p.strange = Some("Timewarped Wisdomball: helpful refreshes".into())
            }
            Effect::HurtByTier => self.p.pending = Pending::Bill,
            Effect::MagnetizeTo => {
                let mech = Draw::Minion {
                    filter: Filter {
                        tribe: tribe_bit("MECHANICAL"),
                        kw: MAGNETIC,
                        ..Default::default()
                    },
                    tier: Tier::Any,
                };
                if let Some(t) = about.filter(|t| self.at(*t).is_some()) {
                    self.effect(&Effect::Discover(mech), me, None, tier, 0, false);
                    self.p.pending = Pending::Attach(t)
                }
            }
            Effect::GetTwice(draw) => {
                let options = self.options(*draw, None, tier);
                if let Some(id) = self.draw(&options, Place::Hand) {
                    self.give(id);
                    self.give(id)
                }
            }
            Effect::Bet(win, tie) => add(&mut self.p.bet, (*win, *tie)),
            Effect::IfAttack(n, inner) => {
                if let Some(u) = self.unit(me)
                    && u.a >= *n
                    && !std::mem::replace(&mut u.done, true)
                {
                    self.run(inner, me, about, tier, spell)
                }
            }
            Effect::PassCopies(_) | Effect::Combat => {}
            Effect::Refill(draw) => {
                let target = about.and_then(|t| self.unit(t).cloned());
                let options = self.options(*draw, target.as_ref(), tier);
                let n = match draw {
                    Draw::Spell { .. } => self.p.shop.len().max(1),
                    _ => self.shop_size(),
                };
                self.p.shop.clear();
                for _ in 0..n {
                    self.offer(&options)
                }
                if !matches!(draw, Draw::Spell { .. }) {
                    let spells = self.options(
                        Draw::Spell {
                            tier: Tier::Any,
                            cost: None,
                        },
                        None,
                        0,
                    );
                    self.offer(&spells)
                }
            }
            Effect::RefillHigher => {
                let old = std::mem::take(&mut self.p.shop);
                for u in old {
                    let d = rules.get(u.id);
                    let up = (d.tier + 1).min(6);
                    let draw = if d.minion() {
                        Draw::Minion {
                            filter: Filter::default(),
                            tier: Tier::Is(up),
                        }
                    } else {
                        Draw::Spell {
                            tier: Tier::Is(up),
                            cost: None,
                        }
                    };
                    let options = self.options(draw, None, 0);
                    self.offer(&options)
                }
            }
            Effect::StealRandom | Effect::StealStrongest => {
                let mut from: Vec<usize> = (0..self.p.shop.len())
                    .filter(|n| rules.get(self.p.shop[*n].id).minion())
                    .collect();
                if *e == Effect::StealStrongest {
                    let top = from.iter().map(|n| self.p.shop[*n].a).max();
                    from.retain(|n| Some(self.p.shop[*n].a) == top)
                }
                if !from.is_empty() && self.p.hand.len() < HAND {
                    let n = from[self.chance.pick(from.len())];
                    let u = self.p.shop.remove(n);
                    self.receive(u)
                }
            }
            Effect::Fodder(n, turns) => self.wait(*n, *turns),
            Effect::ImproveFuture => {
                let Some(id) = self.acting else { return };
                let Some(b) = rules.get(id).spell_stats() else {
                    return;
                };
                match self.p.future.iter_mut().find(|x| x.0 == id) {
                    Some(x) => {
                        x.1 += b.0;
                        x.2 += b.1
                    }
                    None => self.p.future.push((id, b.0, b.1)),
                }
                let p = &mut *self.p;
                for u in p.board.iter_mut().chain(&mut p.hand).chain(&mut p.shop) {
                    if u.id == id {
                        let n = u.n.unwrap_or(b);
                        u.n = Some((n.0 + b.0, n.1 + b.1))
                    }
                }
            }
            Effect::Ready => {
                if let Some(u) = self.unit(me) {
                    u.used = false
                }
            }
            Effect::Absorb => {
                let (a, h) = self.eaten;
                self.buff(me, a, h, 0, false)
            }
            Effect::Satellites(n, golden) => {
                let key = ["BG31_171t", "BG31_171_Gt"][usize::from(*golden)];
                if let (Some(sold), Some(id)) = (self.sold.clone(), rules.id(key)) {
                    for _ in 0..*n {
                        let mut u = self.make(id, Place::Hand);
                        u.a = sold.a;
                        u.h = sold.h;
                        u.kw |= sold.kw & BONUS;
                        self.receive(u)
                    }
                }
            }
            Effect::GetAndTrigger(draw, n) => {
                let options = self.options(*draw, None, tier);
                for _ in 0..*n {
                    if let Some(id) = self.draw(&options, Place::Hand) {
                        self.give(id);
                        let e: Vec<Effect> =
                            rules.get(id).script.effects(When::Play).cloned().collect();
                        self.run(&e, 0, None, tier, false)
                    }
                }
            }
            Effect::EachType(a, h) => {
                // One minion of each type. A minion can only be picked once.
                let mut used = vec![];
                for i in 0..TRIBES.len() {
                    let from: Vec<i32> = self
                        .p
                        .board
                        .iter()
                        .filter(|u| self.tribes(u) & (1 << i) != 0 && !used.contains(&u.uid))
                        .map(|u| u.uid)
                        .collect();
                    if !from.is_empty() {
                        let t = from[self.chance.pick(from.len())];
                        used.push(t);
                        self.buff(t, *a, *h, 0, false)
                    }
                }
            }
            Effect::Golden => {
                if let Some(u) = about.and_then(|t| self.unit(t)) {
                    let d = rules.get(u.id);
                    if !u.golden
                        && let Some(id) = d.twin
                    {
                        let g = rules.get(id);
                        u.a += g.a - d.a;
                        u.h += g.h - d.h;
                        u.kw |= g.kw;
                        u.id = id;
                        u.golden = true
                    }
                }
            }
            Effect::Consume(n) => {
                let Some(t) = about else { return };
                for _ in 0..*n {
                    self.consume(t)
                }
            }
            Effect::Deity(a, h) => add(&mut self.p.deity, (*a, *h)),
            Effect::TransformUp => {
                let Some(id) = about.and_then(|t| self.unit(t)).map(|u| u.id) else {
                    return;
                };
                let up = rules.get(id).tier + 1;
                let options = self.options(
                    Draw::Minion {
                        filter: Filter::default(),
                        tier: Tier::Is(up.min(6)),
                    },
                    None,
                    0,
                );
                if let Some(new) = self.chance.card(&options, Place::Board)
                    && let Some(u) = about.and_then(|t| self.unit(t))
                {
                    let d = rules.get(new);
                    u.id = new;
                    u.golden = d.golden;
                    u.kw = d.kw
                }
            }
        }
        let _ = spell;
    }
    /// A Demon eats a random Tavern minion.
    fn consume(&mut self, uid: i32) {
        let from: Vec<usize> = (0..self.p.shop.len())
            .filter(|n| self.rules.get(self.p.shop[*n].id).minion())
            .collect();
        if !from.is_empty() {
            let n = from[self.chance.pick(from.len())];
            self.eat(uid, n)
        }
    }
    fn eat(&mut self, uid: i32, shop: usize) {
        let food = self.p.shop.remove(shop);
        self.fed(uid, &food)
    }
    pub(super) fn fed(&mut self, uid: i32, food: &Unit) {
        self.buff(uid, food.a, food.h, food.kw & BONUS, false);
        self.eaten = (food.a, food.h);
        for other in self.board_ids() {
            self.trigger(other, When::Consumed, None)
        }
    }
    pub(super) fn draw(&mut self, options: &[Id], place: Place) -> Option<Id> {
        match options {
            [] => None,
            [one] => Some(*one),
            _ => self.chance.card(options, place),
        }
    }
    fn tavern(&mut self, filter: Filter, a: i32, h: i32, turn_only: bool) {
        self.p.tavern.push((filter, a, h, turn_only));
        let rules = self.rules;
        for u in &mut self.p.shop {
            let d = rules.get(u.id);
            if d.minion() && accepts(&filter, d.tribes, u.kw, d.tier) {
                u.a += a;
                u.h += h
            }
        }
    }
    pub(super) fn buff(&mut self, uid: i32, a: i32, h: i32, kw: u16, until_next: bool) {
        let Some(u) = self.unit(uid) else { return };
        u.a += a;
        u.h += h;
        if until_next {
            u.temp |= kw & !u.kw
        }
        let gained = kw & BONUS & !u.kw != 0;
        u.kw |= kw;
        if self.at(uid).is_none() {
            return;
        }
        if a > 0 || h > 0 {
            self.grew(uid, a, h)
        }
        if gained {
            for other in self.board_ids() {
                self.trigger(other, When::GainKeyword, Some(uid))
            }
            self.count_down(1, |w| match w {
                When::Keywords(n) => Some(n),
                _ => None,
            })
        }
    }
}
/// Adds a player's bonus to every effect of a spell that gives stats.
fn strengthen(effects: &mut [Effect], extra: (i32, i32)) {
    for x in effects {
        match x {
            Effect::Buff { a, h, .. }
            | Effect::Tavern { a, h, .. }
            | Effect::TavernSameType(a, h)
            | Effect::ShareType(a, h)
            | Effect::Growth(_, a, h)
            | Effect::EachType(a, h)
            | Effect::Aura(_, a, h)
                if (*a, *h) != (0, 0) =>
            {
                *a += extra.0;
                *h += extra.1
            }
            Effect::Repeat(_, inner) => strengthen(inner, extra),
            _ => {}
        }
    }
}
/// The current numbers of a card that grows every turn.
fn ripen(effects: &mut [Effect], u: &Unit) {
    let times = 1 + u.age;
    for e in effects {
        match e {
            Effect::Gold(n) => *n *= times,
            Effect::Get(_, n) => *n *= times as usize,
            Effect::Discover(Draw::Minion {
                tier: Tier::Is(n), ..
            }) => *n = (*n + u.age).min(6),
            Effect::Mate(inner) | Effect::Extra(Extra::Queue(inner)) => ripen(inner, u),
            Effect::Extra(x) => x.ripen(times, u.n),
            _ => {}
        }
    }
}
