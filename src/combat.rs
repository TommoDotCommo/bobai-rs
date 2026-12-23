//! Deterministic Solo and Duos trials, including summons, Reborn and Rally.
use crate::model::*;
use std::{collections::VecDeque, sync::Mutex};

mod timewarp;
pub use timewarp::follows;

#[derive(Clone, Copy)]
enum DamageSource {
    Warden,
    Baneling,
    Battlecruiser,
    Ragnaros,
}

#[derive(Clone, Copy)]
struct DamageEvent {
    source: DamageSource,
    actor: u32,
    amount: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatEvent {
    pub friendly: bool,
    pub kind: &'static str,
    pub detail: String,
}

#[derive(Clone, Copy)]
struct Recorder<'a> {
    friendly: bool,
    events: &'a Mutex<Vec<CombatEvent>>,
}

use rand::{Rng, SeedableRng, rngs::StdRng};
#[derive(Clone, Copy, Default)]
struct Unit<'a> {
    name: &'a str,
    a: i32,
    h: i32,
    base: i32,
    taunt: bool,
    shield: bool,
    reborn: bool,
    wind: bool,
    poison: bool,
    venom: bool,
    gold: bool,
    beast: bool,
    mech: bool,
    undead: bool,
    boar: bool,
    tags: CombatTags,
    rally: bool,
    attack_immune: bool,
    printed: u8,
    dragon: bool,
    elemental: bool,
    resilient: bool,
    stealth: bool,
    tribes: u16,
    base_health: i32,
    last_health: i32,
    base_reborn: bool,
    avenge: u8,
    stored: u8,
    tier: i32,
    script: Option<(i32, i32)>,
    opened: bool,
    piper_hits: u8,
    rituals: u16,
    /// The other half of a combined minion.
    half: Option<&'a str>,
    serial: u32,
    // Only kept for a ledger. No forecast reads them.
    kept: (i32, i32),
    lost: i32,
    keeps: u8,
    avenge_every: u8,
    losses: u8,
    /// Damage a Divine Shield just stopped.
    blocked: i32,
    /// A Divine Shield it keeps after the fight.
    gifted: bool,
    /// Other minions' Deathrattles belong to it, see `Side::learned`.
    taught: bool,
    /// Deathrattles handed over by Leapfroggers and Nightmares, then golden ones.
    frogs: [u8; 2],
    nightmares: [u8; 2],
}
impl<'a> Unit<'a> {
    fn aberration(&self) -> bool {
        self.tribes & (1 << 10) != 0 && !matches!(self.name, "Y'Shaarj" | "C'Thun" | "N'Zoth")
    }
    fn from(c: &'a Card, cat: &'a Catalog) -> Self {
        Self {
            half: half(c, cat).map(|d| d.name.as_str()),
            ..Self::from_fields(c, &c.name, cat.cards.get(&c.card_id))
        }
    }
    fn from_fields(c: &Card, name: &'a str, def: Option<&Def>) -> Self {
        let natural_immunity = matches!(name, "Warpwing" | "Viper" | "Timewarped Viper")
            || def.is_some_and(|d| d.has("IMMUNE_WHILE_ATTACKING"));
        let mut u = Self {
            tags: c.combat,
            rally: def.is_some_and(|d| d.has("BACON_RALLY") || d.text.contains("Rally:")),
            attack_immune: c.immune_while_attacking.unwrap_or(natural_immunity),
            name,
            last_health: c.health,
            base_health: def.map_or(c.health, |d| d.health),
            base_reborn: def.is_some_and(|d| d.has("REBORN")),
            elemental: c.is("ELEMENTAL"),
            resilient: c
                .resilient
                .unwrap_or_else(|| def.is_some_and(|d| d.has("KEYWORD_RESILIENT"))),
            stealth: c
                .stealth
                .unwrap_or_else(|| def.is_some_and(|d| d.has("STEALTH"))),
            tribes: [
                "BEAST",
                "DEMON",
                "DRAGON",
                "ELEMENTAL",
                "MECHANICAL",
                "MURLOC",
                "NAGA",
                "PIRATE",
                "QUILBOAR",
                "UNDEAD",
                "ABERRATION",
            ]
            .iter()
            .enumerate()
            .fold(0, |bits, (i, t)| {
                bits | ((c.is(t) || i == 4 && c.is("MECH")) as u16) << i
            }),
            avenge: c.combat.avenge_progress,
            stored: 0,
            script: c.script_stats,
            opened: c.after_opening,
            piper_hits: 0,
            rituals: c.rituals.unwrap_or_default().min(100),
            half: None,
            serial: 0,
            kept: (0, 0),
            lost: 0,
            keeps: 0,
            avenge_every: 0,
            losses: 0,
            blocked: 0,
            gifted: false,
            taught: false,
            frogs: [0; 2],
            nightmares: [0; 2],
            a: c.attack,
            h: c.health,
            base: def.map_or(c.attack, |d| d.attack),
            taunt: c.taunt,
            shield: c.divine_shield,
            reborn: c.reborn,
            wind: c.windfury,
            poison: c.poisonous,
            venom: c.venomous,
            gold: c.golden,
            beast: c.is("BEAST"),
            mech: c.is("MECHANICAL") || c.is("MECH"),
            undead: c.is("UNDEAD"),
            boar: c.is("QUILBOAR"),
            printed: if natural_immunity { 128 } else { 0 },
            dragon: c.is("DRAGON"),
            tier: c.tier.max(1),
        };
        for (i, m) in [
            "TAUNT",
            "DIVINE_SHIELD",
            "WINDFURY",
            "VENOMOUS",
            "POISONOUS",
            "KEYWORD_RESILIENT",
            "STEALTH",
        ]
        .iter()
        .enumerate()
        {
            if def.is_some_and(|d| d.has(m)) {
                u.printed |= 1 << i
            }
        }
        u
    }
    fn generated(d: &'a Def) -> Self {
        let c = Card {
            attack: d.attack,
            health: d.health,
            tier: d.tier,
            tribes: d.tribes.clone(),
            ..Default::default()
        };
        Self::from_fields(&c, &d.name, Some(d)).plain_copy()
    }
    fn plain_copy(self) -> Self {
        let k = self.printed;
        Self {
            a: self.base,
            h: self.base_health.max(1),
            reborn: self.base_reborn,
            rituals: 0,
            piper_hits: 0,
            avenge: 0,
            stored: 0,
            kept: (0, 0),
            lost: 0,
            losses: 0,
            blocked: 0,
            gifted: false,
            taught: false,
            frogs: [0; 2],
            nightmares: [0; 2],
            taunt: k & 1 != 0,
            shield: k & 2 != 0,
            wind: k & 4 != 0,
            venom: k & 8 != 0,
            poison: k & 16 != 0,
            resilient: k & 32 != 0,
            stealth: k & 64 != 0,
            attack_immune: k & 128 != 0,
            tags: Default::default(),
            ..self
        }
    }
    fn mult(self) -> i32 {
        if self.gold { 2 } else { 1 }
    }
    fn hit(&mut self, target: &mut Self) {
        if self.a <= 0 {
            return;
        }
        target.last_health = target.last_health.max(target.h);
        if target.shield {
            target.blocked += self.a;
            if target.tags.extra_shields > 0 {
                target.tags.extra_shields -= 1;
            } else {
                target.shield = false;
            }
        } else if self.poison || self.venom {
            target.lost += target.h;
            target.h = 0;
            self.venom = false
        } else {
            target.lost += self.a;
            target.h -= self.a
        }
    }
    /// Stats the minion still has after the fight.
    fn keep(&mut self, a: i32, h: i32) {
        self.kept.0 += a;
        self.kept.1 += h
    }
    fn strike(&mut self, target: &mut Self) -> i32 {
        let attack = self.a;
        if target.resilient {
            self.a = attack / 2 + attack % 2;
        }
        let amount = self.a;
        self.hit(target);
        self.a = attack;
        amount
    }
    fn gem(&mut self, g: Gems, n: i32) {
        self.a += g.0 * n;
        self.h += g.1 * n
    }
}
/// What set off a card during a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// Its Deathrattle ran, also when another card set it off.
    Dies,
    Rallies,
    Avenges,
    Attacked,
    Hurt,
    /// A friendly minion lost Divine Shield.
    ShieldLost,
    /// A friendly minion died.
    FriendDies,
    /// A friendly minion with a Deathrattle died.
    DeathrattleDies,
    /// The seventh minion arrived.
    Fills,
    Survives,
    /// It killed a minion.
    Kills,
    /// A friendly minion was summoned.
    Summons,
    /// The minion itself died, once however many Deathrattles ran.
    Falls,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    pub name: String,
    pub golden: bool,
    pub cue: Cue,
    /// Board position before the fight. Summoned minions have none.
    pub slot: Option<usize>,
}
/// What one minion takes home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub a: i32,
    pub h: i32,
    pub taunt: bool,
    pub shield: bool,
    pub reborn: bool,
    pub windfury: bool,
    pub venomous: bool,
    /// Numbers of a card that improved itself.
    pub script: Option<(i32, i32)>,
}
/// Everything that lasts beyond one player's fight.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spoils {
    pub moments: Vec<Moment>,
    /// One entry for each minion that went into the fight.
    pub kept: Vec<Kept>,
    pub gems: Gems,
    pub beasts: i32,
    pub undead: i32,
    pub automata: i32,
    pub deity: (i32, i32),
    /// Friendly minions that died.
    pub deaths: i32,
    /// Attacks by friendly minions.
    pub attacks: i32,
}
#[derive(Clone)]
struct Ledger<'a> {
    seat: usize,
    before: Vec<Unit<'a>>,
    gems: Gems,
    beasts: i32,
    undead: i32,
    automata: i32,
    deity: Option<Deity>,
    out: Spoils,
}
#[derive(Clone)]
struct Side<'a> {
    ledger: Option<Box<Ledger<'a>>>,
    units: Vec<Unit<'a>>,
    hand_stats: &'a [Card],
    shredder: Vec<Unit<'a>>,
    deity: Option<Deity>,
    fallen_aberrations: Vec<Unit<'a>>,
    dead_mechs: Vec<Unit<'a>>,
    salvaged: Vec<Unit<'a>>,
    pools: Option<std::sync::Arc<[Vec<Unit<'a>>; 3]>>,
    g: Gems,
    automata: i32,
    cursor: usize,
    aura: i32,
    beasts: i32,
    undead: i32,
    whelp: Option<i32>,
    secrets: Vec<Trap>,
    damage: VecDeque<DamageEvent>,
    immediate_attacks: VecDeque<u32>,
    next_serial: u32,
    recorder: Option<Recorder<'a>>,
    partner_deity: i32,
    creation: Option<Unit<'a>>,
    reanimation: Option<(usize, Unit<'a>)>,
    deaths: u32,
    power: Option<FightPower>,
    /// Deathrattles a minion gained from others, by its serial number.
    learned: Vec<(u32, Unit<'a>)>,
    /// The same for Rallies.
    rallies: Vec<(u32, Unit<'a>)>,
    /// The Tavern Tier behind this board. Zero if nobody told.
    tier: i32,
    /// A Timewarped minion is here, so their effects are worth a look.
    warped: bool,
    /// Growth since this board was seen. Nothing for boards of this turn.
    drift: Option<crate::drift::Drift>,
}
impl<'a> Side<'a> {
    fn new(board: &'a [Card], cat: &'a Catalog, g: Gems) -> Self {
        // Build a stable pool once per matchup, shared by every trial.
        let pools = board
            .iter()
            .chain(board.iter().flat_map(|c| c.shredder_hand.iter().flatten()))
            .any(|c| {
                matches!(
                    c.name.as_str(),
                    "Ghastcoiler" | "Deathly Striker" | "Timewarped Tide Razor"
                )
            })
            .then(|| {
                let mut defs: Vec<_> = cat
                    .cards
                    .values()
                    .filter(|d| d.is_pool_minion && d.normal_db.is_none() && d.health > 0)
                    .collect();
                defs.sort_by_key(|d| &d.card_id);
                let mut pools = [vec![], vec![], vec![]];
                for d in defs {
                    if d.tribes
                        .iter()
                        .any(|t| matches!(t.as_str(), "PIRATE" | "ALL"))
                    {
                        pools[2].push(Unit::generated(d));
                    }
                    if d.has("DEATHRATTLE") && d.name != "Ghastcoiler" {
                        pools[0].push(Unit::generated(d));
                    }
                    if d.tribes
                        .iter()
                        .any(|t| matches!(t.as_str(), "UNDEAD" | "ALL"))
                    {
                        pools[1].push(Unit::generated(d));
                    }
                }
                std::sync::Arc::new(pools)
            });
        let hand_stats = board
            .iter()
            .find_map(|c| c.shredder_hand.as_deref())
            .unwrap_or_default();
        let mut side = Self {
            drift: None,
            ledger: None,
            pools,
            deity: None,
            fallen_aberrations: vec![],
            dead_mechs: vec![],
            salvaged: vec![],
            hand_stats,
            shredder: hand_stats
                .iter()
                .filter(|v| v.health > 0 && v.unlocked_minion())
                .map(|v| Unit::from(v, cat))
                .collect(),
            units: board
                .iter()
                .filter(|c| c.health > 0)
                .enumerate()
                .map(|(i, c)| Unit {
                    serial: i as u32 + 1,
                    ..Unit::from(c, cat)
                })
                .collect(),
            g,
            automata: board
                .iter()
                .filter_map(|c| c.automaton_count)
                .max()
                .unwrap_or(0),
            cursor: 0,
            // Opening stats include the aura, newly summoned units do not.
            aura: board
                .iter()
                .filter(|c| c.after_opening && c.name == "Humming Bird")
                .map(|c| if c.golden { 2 } else { 1 })
                .sum(),
            beasts: board
                .iter()
                .filter_map(|c| c.combat.beast_aura)
                .max()
                .unwrap_or(0),
            // Opening bodies already include the aura. Only new summons need it.
            undead: board
                .iter()
                .filter_map(|c| c.undead_bonus)
                .max()
                .unwrap_or(0),
            whelp: None,
            secrets: vec![],
            damage: VecDeque::new(),
            immediate_attacks: VecDeque::new(),
            next_serial: board.len() as u32 + 1,
            recorder: None,
            partner_deity: 0,
            creation: None,
            reanimation: None,
            deaths: 0,
            power: None,
            learned: vec![],
            rallies: vec![],
            tier: 0,
            warped: board
                .iter()
                .chain(hand_stats)
                .any(|c| c.name.starts_with("Timewarped ")),
        };
        side.reopen();
        side
    }
    fn from_seen(s: &'a crate::log::Seen, cat: &'a Catalog) -> Self {
        let mut side = Self::new(&s.board, cat, s.gems);
        side.load_effects(s, cat);
        side
    }
    fn load_effects(&mut self, s: &'a crate::log::Seen, cat: &'a Catalog) {
        self.creation = s.creation.as_deref().map(|c| Unit::from(c, cat));
        self.reanimation = s
            .reanimation
            .as_ref()
            .map(|c| ((c.zone_position - 1).max(0) as usize, Unit::from(c, cat)));
        self.deity = s.deity;
        self.tier = s.tier;
        self.drift = s.drift;
        self.whelp = s.whelp;
        self.power = s.power;
        self.secrets = traps(&s.secrets);
    }
    /// Gives an old board one of its likely sizes. A minion that was only added
    /// for a comparison is new and stays as it is.
    fn grow(&mut self, rng: &mut StdRng) {
        let Some(drift) = self.drift else { return };
        let scale = drift.scale(rng);
        for u in self.units.iter_mut().filter(|u| u.opened) {
            (u.a, u.h) = (scale(u.a), scale(u.h));
            u.last_health = scale(u.last_health);
        }
    }
    fn record(&self, kind: &'static str, detail: impl FnOnce() -> String) {
        if let Some(r) = self.recorder {
            r.events.lock().unwrap().push(CombatEvent {
                friendly: r.friendly,
                kind,
                detail: detail(),
            });
        }
    }
    /// Starts writing down what lasts. Call before anything opens.
    fn track(&mut self, seat: usize, cat: &Catalog, board: &[Card]) {
        static AVENGE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new(r"Avenge \((\d)\)").unwrap());
        for (u, c) in self
            .units
            .iter_mut()
            .zip(board.iter().filter(|c| c.health > 0))
        {
            let text = cat.cards.get(&c.card_id).map_or("", |d| &d.text);
            u.avenge_every = AVENGE
                .captures(text)
                .and_then(|m| m[1].parse().ok())
                .unwrap_or(0)
        }
        for i in 0..self.units.len() {
            let near = [i.checked_sub(1), Some(i + 1)]
                .into_iter()
                .flatten()
                .filter_map(|k| self.units.get(k))
                .filter(|p| p.name == "Persistent Poet" && self.units[i].dragon)
                .map(|p| p.mult() as u8)
                .max()
                .unwrap_or(0);
            let all = if timewarp::dragon(&self.units[i]) {
                self.poetry()
            } else {
                0
            };
            let u = &mut self.units[i];
            let own = if u.name == "Tarecgosa" {
                u.mult() as u8
            } else {
                0
            };
            u.keeps = own.max(near).max(all)
        }
        self.ledger = Some(Box::new(Ledger {
            seat,
            before: self.units.clone(),
            gems: self.g,
            beasts: self.beasts,
            undead: self.undead,
            automata: self.automata,
            deity: self.deity,
            out: Spoils {
                kept: vec![Kept::default(); self.units.len()],
                ..Default::default()
            },
        }))
    }
    fn note(&mut self, u: Unit<'a>, cue: Cue) {
        if let Some(l) = &mut self.ledger {
            let slot = (u.serial as usize).wrapping_sub(1);
            l.out.moments.push(Moment {
                name: u.name.into(),
                golden: u.gold,
                cue,
                slot: (slot < l.before.len()).then_some(slot),
            })
        }
    }
    /// Every living minion with one of these names notices something.
    fn notice(&mut self, name: &str, cue: Cue) {
        if self.ledger.is_none() {
            return;
        }
        for i in 0..self.units.len() {
            if self.units[i].name == name && self.units[i].h > 0 {
                self.note(self.units[i], cue)
            }
        }
    }
    /// Writes down what a minion keeps when it leaves the fight.
    fn take_home(&mut self, u: &Unit<'a>) {
        let Some(l) = &mut self.ledger else { return };
        let slot = (u.serial as usize).wrapping_sub(1);
        // Sandy turns back after the fight and keeps nothing.
        let Some(old) = l.before.get(slot).filter(|b| b.name == u.name) else {
            return;
        };
        let k = &mut l.out.kept[slot];
        (k.a, k.h) = u.kept;
        k.shield = u.gifted && !old.shield;
        if u.keeps > 0 {
            let n = i32::from(u.keeps);
            (k.a, k.h) = (n * (u.a - old.a).max(0), n * (u.h + u.lost - old.h).max(0));
            k.taunt = u.taunt && !old.taunt;
            k.shield |= u.shield && !old.shield;
            k.reborn = u.reborn && !old.reborn;
            k.windfury = u.wind && !old.wind;
            k.venomous = u.venom && !old.venom
        }
        if matches!(u.name, "Lurking Leviathan" | "The Last One Standing") && u.script != old.script
        {
            k.script = u.script
        }
    }
    /// The board leaves the fight standing.
    fn stand_down(&mut self) {
        for u in std::mem::take(&mut self.units) {
            self.take_home(&u);
            if matches!(u.name, "Free Travel Winner" | "Timewarped Winner") {
                self.note(u, Cue::Survives)
            }
        }
    }
    fn spoils(&mut self) -> Option<(usize, Spoils)> {
        self.stand_down();
        let mut l = self.ledger.take()?;
        l.out.gems = (self.g.0 - l.gems.0, self.g.1 - l.gems.1);
        l.out.beasts = self.beasts - l.beasts;
        l.out.undead = self.undead - l.undead;
        l.out.automata = self.automata - l.automata;
        if let (Some(a), Some(b)) = (self.deity, l.deity) {
            l.out.deity = (a.attack - b.attack, a.health - b.health)
        }
        Some((l.seat, l.out))
    }
    fn slot(&self, serial: u32) -> Option<usize> {
        self.units.iter().position(|u| u.serial == serial)
    }
    fn remember_death(&mut self, c: Unit<'a>) {
        self.record("Death", || c.name.into());
        if let Some(l) = &mut self.ledger {
            l.out.deaths += 1;
            self.take_home(&c);
            if c.name == "San'layn Scribe" {
                self.note(c, Cue::Falls)
            }
            self.notice("Crypt Crawler", Cue::FriendDies);
            if own_death(&c) {
                self.notice("Shackled Shade", Cue::DeathrattleDies)
            }
            for i in 0..self.units.len() {
                let u = &mut self.units[i];
                if u.avenge_every > 0 && u.h > 0 {
                    u.losses += 1;
                    if u.losses == u.avenge_every {
                        u.losses = 0;
                        self.note(self.units[i], Cue::Avenges)
                    }
                }
            }
        }
        if c.aberration() && self.fallen_aberrations.len() < 4 {
            self.fallen_aberrations.push(c);
        }
        if c.mech && self.dead_mechs.len() < 4 {
            self.dead_mechs.push(c.plain_copy());
        }
    }
    fn casualty(&mut self, i: usize, c: Unit<'a>, rng: &mut StdRng) {
        self.remember_death(c);
        self.death_effects(i, c, rng);
    }
    fn death_effects(&mut self, i: usize, c: Unit<'a>, rng: &mut StdRng) {
        self.mourn(&c);
        if own_death(&c) {
            for u in &self.units {
                if u.name == FISH && u.serial != c.serial {
                    let gained = std::iter::repeat_n((u.serial, c), u.mult() as usize);
                    self.learned.extend(gained)
                }
            }
        }
        let aberration = c.aberration();
        let mut blessings = 0;
        let mut deity = 0;
        for u in &mut self.units {
            if u.name == "Timewarped Cage Gnawer" {
                u.avenge += 1;
                if u.avenge >= 3 {
                    u.avenge = 0;
                    blessings += 2 * u.mult();
                }
            }
            if u.name == "Vindictive Preacher" {
                u.avenge += 1;
                if u.avenge >= 3 {
                    u.avenge = 0;
                    deity += 7 * u.mult();
                }
            }
            if u.name == "Merciless Warden" {
                u.avenge += 1;
                if u.avenge >= 4 {
                    u.avenge = 0;
                    for _ in 0..u.mult() {
                        self.damage.push_back(DamageEvent {
                            source: DamageSource::Warden,
                            actor: u.serial,
                            amount: u.a,
                        });
                    }
                }
            }
            if u.name == "Deathly Striker" {
                u.avenge += 1;
                if u.avenge == 4 {
                    u.avenge = 0;
                    u.stored = (u.stored + u.mult() as u8).min(10);
                }
            }
        }
        if blessings > 0 {
            self.bless(blessings)
        }
        if deity > 0 {
            self.deity_buff(deity, deity);
        }
        self.death(i, c, rng);
        if self.units.len() < 7
            && let Some(pos) = self.secrets.iter().position(|t| *t == Trap::Redemption)
        {
            self.secrets.remove(pos);
            self.record("Secret", || format!("Redemption → {}", c.name));
            let mut slot = self.units.len();
            self.return_one(&mut slot, c, true, rng);
        }
        if aberration
            && let Some(d) = &mut self.deity
            && d.remaining > 0
        {
            d.remaining -= 1;
            if d.remaining == 0 {
                self.awaken(i, rng);
            }
        }
        let Some(size) = self.whelp else { return };
        self.deaths += 1;
        if !self.deaths.is_multiple_of(4) {
            return;
        }
        self.whelp = Some(size + 1);
        let mut slot = self.units.len();
        let fits = slot < 7;
        self.summon(
            rng,
            &mut slot,
            Unit {
                name: "Onyxian Whelp",

                a: size,
                h: size,
                base: size,
                dragon: true,
                tier: 1,
                ..Default::default()
            },
            1,
        );
        if fits {
            self.immediate_attacks
                .push_back(self.units.last().unwrap().serial);
        }
    }
    // Whelps are inserted on the right. Their immediate attack must not
    // spend the next regular minion's turn.
    fn immediate(&mut self, other: &mut Self, rng: &mut StdRng) {
        let Some(serial) = self.immediate_attacks.pop_front() else {
            return;
        };
        let Some(i) = self.slot(serial) else { return };
        if self.units[i].a <= 0 || other.units.is_empty() {
            return;
        }
        let next = self.units.get(self.cursor).map(|u| u.serial);
        let fallback = self.cursor;
        self.cursor = i;
        self.record("Immediate", || self.units[i].name.into());
        self.attack(other, rng);
        self.cursor = next
            .and_then(|id| self.slot(id))
            .unwrap_or(fallback.min(self.units.len()));
    }
    fn type_targets(&self, rng: &mut StdRng) -> Vec<usize> {
        use rand::seq::SliceRandom;
        let mut ids: Vec<_> = (0..self.units.len()).collect();
        ids.shuffle(rng);
        ids.sort_by_key(|&i| self.units[i].tribes.count_ones());
        let mut used = 0;
        ids.retain(|&i| {
            let free = self.units[i].tribes & !used;
            if free == 0 {
                return false;
            }
            used |= 1 << free.trailing_zeros();
            true
        });
        ids
    }
    fn awaken(&mut self, i: usize, rng: &mut StdRng) {
        let Some(d) = self.deity else { return };
        let Some(name) = d.name() else { return };
        if self.units.len() >= 7 {
            return;
        }
        let mut slot = i.min(self.units.len());
        let start = slot;
        self.summon(
            rng,
            &mut slot,
            Unit {
                name,
                a: d.attack,
                h: d.health,
                base: d.attack,
                base_health: d.health,
                last_health: d.health,
                taunt: name == "N'Zoth",
                tier: 1,
                tribes: 1 << 10,
                ..Default::default()
            },
            1,
        );
        if name == "C'Thun" && self.units.len() > 1 {
            let mut a = self.units[start].a;
            let mut h = self.units[start].h;
            let mut ids = (0..self.units.len())
                .filter(|&k| k != start)
                .collect::<Vec<_>>();
            use rand::seq::SliceRandom;
            ids.shuffle(rng);
            for (k, &j) in ids.iter().enumerate() {
                let left = (ids.len() - k) as i32;
                self.units[j].a += a / left;
                self.units[j].h += h / left;
                a -= a / left;
                h -= h / left;
            }
        }
    }
    fn deity_buff(&mut self, a: i32, h: i32) {
        if let Some(d) = &mut self.deity {
            d.attack += a;
            d.health += h;
        }
        for u in &mut self.units {
            if matches!(u.name, "C'Thun" | "N'Zoth" | "Y'Shaarj") {
                u.a += a;
                u.h += h;
            }
        }
    }
    fn wrecker(&mut self, m: i32) {
        self.deity_buff(4 * m, 4 * m);
        self.partner_deity += 4 * m;
    }
    fn pass_deity_buff(&mut self, ally: &mut Self) {
        let n = std::mem::take(&mut self.partner_deity);
        if n > 0 {
            ally.deity_buff(n, n);
        }
    }
    fn copy_partner(&mut self, ally: &Self, rng: &mut StdRng) {
        self.warped |= ally.warped;
        for u in self
            .units
            .iter_mut()
            .filter(|u| u.name == "Sandy" && !u.opened)
        {
            let Some(hp) = ally.units.iter().map(|c| c.h).max() else {
                continue;
            };
            let mut candidates = ally.units.iter().filter(|c| c.h == hp);
            let n = candidates.clone().count();
            let mut copy = *candidates.nth(rng.gen_range(0..n)).unwrap();
            if u.gold {
                copy.gild()
            }
            copy.opened = true;
            copy.serial = u.serial;
            *u = copy;
        }
    }
    fn start(&mut self, rng: &mut StdRng) {
        if let Some(index) = self
            .units
            .iter()
            .position(|u| u.name == "Stitched Salvager" && !u.opened)
        {
            let gold = self.units[index].gold;
            let mut victims = vec![];
            for k in [index.checked_sub(1), gold.then_some(index + 1)]
                .into_iter()
                .flatten()
            {
                if let Some(&u) = self.units.get(k)
                    && u.name != "Stitched Salvager"
                {
                    self.salvaged.push(u);
                    victims.push(k);
                }
            }
            for k in victims {
                self.units[k].h = 0;
            }
            self.resolve_fallen(rng);
        }
        // Snapshot identities before opening summons can move later sources.
        let mut order = [0; 7];
        for (slot, u) in order.iter_mut().zip(&self.units) {
            *slot = u.serial;
        }
        for serial in order.into_iter().take_while(|id| *id != 0) {
            let Some(i) = self.slot(serial) else { continue };
            let source = self.units[i];
            let m = source.mult();
            if source.opened {
                continue;
            }
            if source.tags.jaws_of_death {
                self.record("Opening", || format!("Jaws of Death → {}", source.name));
                self.trigger(
                    i + 1,
                    Unit {
                        reborn: false,
                        ..source
                    },
                    true,
                    rng,
                );
            }
            match source.name {
                "Timewarped Bubblebot" => {
                    for k in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                        if let Some(u) = self.units.get_mut(k) {
                            if u.shield {
                                u.tags.extra_shields =
                                    u.tags.extra_shields.saturating_add((1 + m) as u8);
                            }
                            u.shield = true;
                        }
                    }
                }
                "Immortal" | "Timewarped Immortal" => {
                    let adjacent = [i.checked_sub(1), Some(i + 1)]
                        .into_iter()
                        .flatten()
                        .filter_map(|k| self.units.get(k))
                        .fold((0, 0), |(a, h), u| (a + u.a, h + u.h));
                    self.units[i].a += adjacent.0 * m;
                    self.units[i].h += adjacent.1 * m;
                }
                "Mantid Queen" => {
                    for _ in 0..self.type_targets(rng).len() * m as usize {
                        let u = &mut self.units[i];
                        u.a += 5;
                        u.h += 5;
                        let mut options = [
                            &mut u.taunt,
                            &mut u.shield,
                            &mut u.reborn,
                            &mut u.wind,
                            &mut u.venom,
                            &mut u.resilient,
                        ];
                        let count = options.iter().filter(|v| !***v).count();
                        let mut avail = options.iter_mut().filter(|v| !***v);
                        if count > 0 {
                            **avail.nth(rng.gen_range(0..count)).unwrap() = true;
                        }
                    }
                }
                "Choral Mrrrglr" => {
                    for u in self.hand_stats.iter().filter(|u| u.minion()) {
                        self.units[i].a += m * u.attack;
                        self.units[i].h += m * u.health;
                    }
                }
                "Costume Enthusiast" => {
                    self.units[i].a += m * self
                        .hand_stats
                        .iter()
                        .filter(|u| u.minion())
                        .map(|u| u.attack)
                        .max()
                        .unwrap_or_default()
                }
                "Fire-forged Evoker" => {
                    if let Some((a, h)) = source.script {
                        for u in self.units.iter_mut().filter(|u| u.dragon) {
                            u.a += a;
                            u.h += h
                        }
                    }
                }
                "Humming Bird" => {
                    self.aura += m;
                    for u in &mut self.units {
                        u.a += m
                    }
                }
                "Electric Synthesizer" => {
                    for (j, u) in self.units.iter_mut().enumerate() {
                        if i != j && u.dragon {
                            u.a += m;
                            u.h += m
                        }
                    }
                }
                "Runic Arcanist" => {
                    for u in &mut self.units {
                        u.a += 2 * m;
                        u.h += 2 * m
                    }
                }
                "Amber Guardian" => {
                    let mut eligible: Vec<_> = self
                        .units
                        .iter()
                        .enumerate()
                        .filter(|(j, u)| i != *j && u.dragon)
                        .map(|(j, _)| j)
                        .collect();
                    for _ in 0..m {
                        if eligible.is_empty() {
                            break;
                        }
                        let j = eligible.swap_remove(rng.gen_range(0..eligible.len()));
                        let u = &mut self.units[j];
                        u.a += 2;
                        u.h += 2;
                        u.shield = true;
                    }
                }
                _ if self.warped => self.open(i, rng),
                _ => {}
            }
        }
    }
    fn stars(&self) -> i32 {
        self.units.iter().map(|u| u.tier.max(1)).sum()
    }
    fn summon(&mut self, rng: &mut StdRng, i: &mut usize, mut c: Unit<'a>, n: i32) {
        c.tribes |= u16::from(c.beast)
            | (u16::from(c.dragon) << 2)
            | (u16::from(c.elemental) << 3)
            | (u16::from(c.mech) << 4)
            | (u16::from(c.boar) << 8)
            | (u16::from(c.undead) << 9);
        c.a += self.aura;
        if c.beast {
            c.a += self.beasts;
            c.h += self.beasts
        }
        if c.undead {
            c.a += self.undead
        }
        for _ in 0..n {
            if c.undead {
                let growth = if self.units.len() >= 7 { 9 } else { 3 };
                for u in self
                    .units
                    .iter_mut()
                    .filter(|u| u.name == "Thundering Abomination")
                {
                    let amount = growth * u.mult();
                    u.a += amount;
                    u.h += amount;
                    u.keep(amount, amount);
                }
            }
            if self.units.len() >= 7 {
                self.record("Overflow", || format!("{} · board full", c.name));
                let triggers = self
                    .units
                    .iter()
                    .filter(|v| v.name == "Catacomb Crasher")
                    .map(|v| v.mult())
                    .sum::<i32>();
                for i in 0..self.units.len() {
                    let source = self.units[i];
                    if source.name == "Saronite Colossus" {
                        let hp = self.units.iter().map(|u| u.h).max().unwrap();
                        let count = self.units.iter().filter(|u| u.h == hp).count();
                        let target = self
                            .units
                            .iter_mut()
                            .filter(|u| u.h == hp)
                            .nth(rng.gen_range(0..count))
                            .unwrap();
                        target.a += 12 * source.mult();
                        target.h += 12 * source.mult();
                    }
                }
                if triggers > 0 {
                    for u in &mut self.units {
                        u.a += 3 * triggers;
                        u.h += 2 * triggers;
                        u.keep(3 * triggers, 2 * triggers);
                    }
                }
                continue;
            }
            let mut c = c;
            if c.beast {
                for u in &mut self.units {
                    if u.name == "Lurking Leviathan" {
                        let (bonus, next) = u.script.unwrap_or((3 * u.mult(), 6 * u.mult()));
                        c.a += bonus;
                        u.script = Some((next, next + 3 * u.mult()));
                    }
                }
                for u in self.units.iter().filter(|u| u.name == "Banana Slamma") {
                    c.a = c.a.saturating_mul(1 + u.mult());
                }
            }
            if c.tribes & (1 << 10) != 0 {
                for u in self.units.iter().filter(|u| u.name == "Tainted Tormentor") {
                    c.a += u.script.map_or(3 * u.mult(), |v| v.0);
                }
                let mut bonus = 0;
                for u in self
                    .units
                    .iter_mut()
                    .filter(|u| u.name == "Erupting Eyestalk")
                {
                    bonus += u.mult();
                    u.a += 2 * u.mult();
                    u.h += u.mult();
                }
                if bonus > 0 {
                    self.deity_buff(2 * bonus, bonus);
                }
            }
            if c.mech {
                for unit in self.units.iter_mut().filter(|u| u.name == "Deflect-o-Bot") {
                    unit.a += 2 * unit.mult();
                    unit.shield = true;
                }
            }
            if c.name == "Ancestral Automaton" {
                for unit in self
                    .units
                    .iter_mut()
                    .filter(|u| u.name == "Ancestral Automaton")
                {
                    unit.a += 4 * unit.mult();
                    unit.h += 2 * unit.mult();
                }
                self.automata += 1;
            }
            if self.power == Some(FightPower::Sprout) {
                c.a += 1;
                c.h += 2;
                c.taunt = true
            }
            self.greet(&mut c);
            if *i < self.cursor {
                self.cursor += 1
            }
            c.last_health = c.h;
            c.serial = self.next_serial;
            self.next_serial += 1;
            self.record("Summon", || {
                format!("{} {}/{} · slot {}", c.name, c.a, c.h, *i + 1)
            });
            self.units.insert(*i, c);
            self.joined();
            if self.units.len() == 7 {
                // The first script tag falls from 1 to 0 on mission completion.
                let mut bonus = 0;
                let mut filled = vec![];
                for u in &mut self.units {
                    if u.name == "Patron Gatherer"
                        && u.script.is_some_and(|(remaining, _)| remaining == 1)
                    {
                        u.script = None;
                        bonus += u.mult();
                        filled.push(*u);
                    }
                }
                if bonus > 0 {
                    for u in &mut self.units {
                        u.a += 2 * bonus;
                        u.h += bonus;
                        u.keep(2 * bonus, bonus);
                    }
                }
                for u in filled {
                    self.note(u, Cue::Fills)
                }
            }
            *i += 1
        }
    }
    fn automaton(
        &mut self,
        rng: &mut StdRng,
        slot: &mut usize,
        gold: bool,
        source: Option<Unit<'a>>,
    ) {
        let m = 1 + i32::from(gold);
        let mut unit = Unit {
            name: "Ancestral Automaton",
            tier: 2,
            mech: true,
            tribes: 1 << 4,
            gold,
            base: 3 * m,
            base_health: 4 * m,
            a: (3 + 4 * self.automata) * m,
            h: (4 + 2 * self.automata) * m,
            ..Default::default()
        };
        if let Some(u) = source {
            unit.taunt = u.taunt;
            unit.shield = u.shield;
            unit.wind = u.wind;
            unit.reborn = u.reborn;
            unit.resilient = u.resilient;
            unit.venom = u.venom;
            unit.stealth = u.stealth;
        }
        self.summon(rng, slot, unit, 1);
    }
    fn builders(&mut self, rng: &mut StdRng) {
        if self.units.len() < 7
            && let Some((slot, mut unit)) = self.reanimation.take()
        {
            self.record("Reanimate", || unit.name.into());
            unit = self.exact(unit);
            let mut i = slot.min(self.units.len());
            self.summon(rng, &mut i, unit, 1);
        }
        self.reinforce(rng);
        while self.units.len() < 7 {
            let Some(i) = self
                .units
                .iter()
                .position(|u| u.name == "Prototype Builder" && u.tags.builder_ready == Some(true))
            else {
                break;
            };
            self.units[i].tags.builder_ready = Some(false);
            let u = self.units[i];
            let mut slot = self.units.len();
            self.automaton(rng, &mut slot, u.gold, Some(u));
        }
    }
    /// Hero Powers that summon one minion as soon as there is space.
    fn reinforce(&mut self, rng: &mut StdRng) {
        if self.units.len() >= 7 {
            return;
        }
        let stat = match self.power {
            Some(FightPower::CopyAttack) => |u: &Unit| u.a,
            Some(FightPower::CopyHealth) => |u: &Unit| u.h,
            Some(FightPower::Tentacle(n)) => {
                self.power = None;
                let mut slot = self.units.len();
                let tentacle = Unit {
                    name: "Ozumat's Tentacle",
                    a: n,
                    h: n,
                    base: 2,
                    base_health: 2,
                    taunt: true,
                    beast: true,
                    printed: 1,
                    tier: 1,
                    ..Default::default()
                };
                return self.summon(rng, &mut slot, tentacle, 1);
            }
            _ => return,
        };
        let Some(top) = self.units.iter().map(stat).max() else {
            return;
        };
        self.power = None;
        let best: Vec<usize> = (0..self.units.len())
            .filter(|k| stat(&self.units[*k]) == top)
            .collect();
        let i = best[rng.gen_range(0..best.len())];
        let copy = self.exact(self.units[i]);
        self.record("Hero Power", || format!("Copy → {}", copy.name));
        self.summon(rng, &mut (i + 1), copy, 1)
    }
    /// A copy to summon. It already includes the auras that summoning adds.
    fn exact(&self, mut c: Unit<'a>) -> Unit<'a> {
        c.a -= self.aura;
        if c.beast {
            c.a -= self.beasts;
            c.h -= self.beasts;
        }
        if c.undead {
            c.a -= self.undead;
        }
        c.kept = (0, 0);
        c
    }
    /// Rokara rewards whoever killed an enemy.
    fn glory(&mut self, i: usize, kills: usize) {
        if self.power == Some(FightPower::Glory) && kills > 0 {
            let u = &mut self.units[i];
            u.a += kills as i32;
            u.keep(kills as i32, 0)
        }
    }
    fn play_gems(&mut self, index: usize, count: i32, rng: &mut StdRng) {
        self.units[index].gem(self.g, count);
        let source = self.units[index];
        if source.name != "Geomagus Roogug" || self.units.len() < 2 {
            return;
        }
        // A copied gem can reach another Roogug. Limit cycles on boards
        // containing only copiers, including two golden copies.
        let mut queue = vec![(index, count * source.mult(), 1u16 << index)];
        let mut remaining = 128;
        while let Some((from, n, visited)) = queue.pop() {
            for _ in 0..n {
                if remaining == 0 {
                    return;
                }
                remaining -= 1;
                let j = rng.gen_range(0..self.units.len() - 1);
                let target = j + usize::from(j >= from);
                let u = &mut self.units[target];
                u.gem(self.g, 1);
                if u.name == "Geomagus Roogug" && visited & (1 << target) == 0 {
                    queue.push((target, u.mult(), visited | (1 << target)));
                }
            }
        }
    }
    fn death(&mut self, i: usize, c: Unit<'a>, rng: &mut StdRng) {
        if c.name == FISH || c.taught {
            let (own, rest) = std::mem::take(&mut self.learned)
                .into_iter()
                .partition(|x: &(u32, Unit)| x.0 == c.serial);
            self.learned = rest;
            for (_, u) in own {
                // The Fish dies with its own stats, not those of the teacher.
                let gained = Unit {
                    a: c.a,
                    h: c.h,
                    last_health: c.last_health,
                    serial: c.serial,
                    reborn: false,
                    ..u
                };
                self.trigger(i.min(self.units.len()), gained, false, rng)
            }
        }
        self.trigger(i.min(self.units.len()), c, false, rng)
    }
    fn trigger(&mut self, mut i: usize, c: Unit<'a>, rally: bool, rng: &mut StdRng) {
        let m = c.mult();
        let titus = self.units.iter().filter(|u| u.name == "Titus Rivendare");
        let times = 1 + titus.map(|u| u.mult()).sum::<i32>().max(self.again());
        let plain = |name: &'static str, a, h| Unit {
            name,
            a,
            h,
            base: a,
            ..Default::default()
        };
        for _ in 0..times {
            if self.recorder.is_some()
                && (scripted_death(c.name)
                    || c.half.is_some_and(scripted_death)
                    || c.tags.earth > 0
                    || c.tags.menace != [0, 0]
                    || c.tags.assemblers != [0, 0]
                    || c.tags.sacrifice
                    || c.tags.golem
                    || c.rituals > 0
                    || c.tags.cruiser.is_some_and(|v| v.death > 0))
            {
                self.record("Deathrattle", || c.name.into());
            }
            let runs = own_death(&c);
            if runs {
                self.note(c, Cue::Dies)
            }
            for name in [Some(c.name), c.half].into_iter().flatten() {
                match name {
                    "N'Zoth" => {
                        if let Some(d) = &mut self.deity {
                            d.remaining = 3;
                        }
                    }
                    "Y'Shaarj" => {
                        for k in 0..self.fallen_aberrations.len().min((2 * m) as usize) {
                            let victim = self.fallen_aberrations[k];
                            let copy = Unit {
                                a: victim.a,
                                h: victim.last_health.max(1),
                                ..victim.plain_copy()
                            };
                            self.summon(rng, &mut i, copy, 1);
                        }
                    }
                    "Stitched Salvager" => {
                        for k in 0..self.salvaged.len() {
                            self.summon(rng, &mut i, self.salvaged[k], 1);
                        }
                    }
                    "C'Thrax Wrecker" => self.wrecker(m),
                    "Drifting Sacrifice" => self.deity_buff(2 * m, m),
                    "Timewarped Converter" => {
                        // The live script includes discard scaling and golden multipliers.
                        if let Some((a, h)) = c.script {
                            self.deity_buff(a, h);
                        }
                    }
                    "Kangor's Apprentice" => {
                        for k in 0..self.dead_mechs.len().min(2 * m as usize) {
                            self.summon(rng, &mut i, self.dead_mechs[k], 1);
                        }
                    }
                    "Ghastcoiler" | "Deathly Striker" | "Timewarped Tide Razor" => {
                        let (pool_id, n) = match name {
                            "Deathly Striker" => (1, i32::from(c.stored)),
                            "Timewarped Tide Razor" => (2, 4 * m),
                            _ => (0, 2 * m),
                        };
                        for _ in 0..n {
                            let Some(pool) = self
                                .pools
                                .as_ref()
                                .map(|p| &p[pool_id])
                                .filter(|p| !p.is_empty())
                            else {
                                break;
                            };
                            let u = pool[rng.gen_range(0..pool.len())];
                            self.summon(rng, &mut i, u, 1);
                        }
                    }
                    "Land Upheaver" => {
                        if let Some((a, h)) = c.script {
                            for u in self.units.iter_mut().filter(|u| u.elemental) {
                                u.a += m * a;
                                u.h += m * h;
                            }
                        }
                    }
                    "Auto Assembler" => self.automaton(rng, &mut i, c.gold, None),
                    "U'cha the Mighty" => {
                        if let Some((a, h)) = c.script {
                            self.summon(
                                rng,
                                &mut i,
                                Unit {
                                    beast: true,
                                    ..plain("Monkey", a, h)
                                },
                                1,
                            );
                        }
                    }
                    "Sewer Lord" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            beast: true,
                            gold: c.gold,
                            ..plain("Sewer Rat", 3 * m, 2 * m)
                        },
                        2,
                    ),
                    "Sewer Rat" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            beast: true,
                            taunt: true,
                            ..plain("Half-Shell", 2 * m, 3 * m)
                        },
                        1,
                    ),
                    "Sneed's New Shredder" | "Timewarped Bassgill" => {
                        let mut pool = self.shredder.clone();
                        for _ in 0..m {
                            let Some(high) = pool.iter().map(|v| v.h).max() else {
                                break;
                            };
                            let mut tied = pool.iter().enumerate().filter(|(_, v)| v.h == high);
                            let n = tied.clone().count();
                            let chosen = tied.nth(rng.gen_range(0..n)).unwrap().0;
                            let mut body = pool.swap_remove(chosen);
                            body.shield = true;
                            self.summon(rng, &mut i, body, 1);
                        }
                    }
                    "Timewarped Festergut" | "Festergut" => {
                        if let Some(body) = self.creation {
                            self.summon(rng, &mut i, body, 1);
                        }
                    }
                    "Wailing Banshee" => {
                        let count = self.units.iter().filter(|u| u.undead).count();
                        if count > 0 {
                            let k = rng.gen_range(0..count);
                            if let Some(v) = self.units.iter_mut().filter(|u| u.undead).nth(k) {
                                v.a += 2 * m;
                                v.h += m;
                            }
                        }
                    }
                    "Foul Egg" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            undead: true,
                            tribes: 1 << 9,
                            ..plain("Undead Chicken", 3 * m, 3 * m)
                        },
                        1,
                    ),
                    "Baneling" => {
                        for _ in 0..m {
                            self.damage.push_back(DamageEvent {
                                source: DamageSource::Baneling,
                                actor: c.serial,
                                amount: c.a,
                            });
                        }
                    }
                    "Manasaber" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            beast: true,
                            taunt: true,
                            ..plain("Cubling", 0, 1)
                        },
                        2 * m,
                    ),
                    "Handless Forsaken" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            undead: true,
                            reborn: true,
                            ..plain("Hand", 2, 1)
                        },
                        m,
                    ),
                    "Harmless Bonehead" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            undead: true,
                            ..plain("Skeleton", 1, 1)
                        },
                        2 * m,
                    ),
                    "Cord Puller" | "Replicating Menace" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            mech: true,
                            ..plain("Microbot", m, m)
                        },
                        if name == "Cord Puller" { 1 } else { 3 },
                    ),
                    "Underrot Spawn" => {
                        self.summon(
                            rng,
                            &mut i,
                            Unit {
                                tribes: 1 << 10,
                                ..plain("Aberrant Tentacle", 1, 1)
                            },
                            m,
                        );
                        for u in &mut self.units {
                            u.a += m
                        }
                    }
                    "Underrot Infestor" => self.summon(
                        rng,
                        &mut i,
                        Unit {
                            tribes: 1 << 10,
                            ..plain("Aberrant Tentacle", c.a + 1, 1)
                        },
                        2 * m,
                    ),
                    "Plaguerunner" => {
                        self.undead += 3 * m;
                        for u in &mut self.units {
                            if u.undead {
                                u.a += 3 * m
                            }
                        }
                    }
                    "Goldrinn, the Great Wolf" => {
                        self.beasts += 6 * m;
                        for u in &mut self.units {
                            if u.beast {
                                u.a += 6 * m;
                                u.h += 6 * m
                            }
                        }
                    }
                    // Adds Tomb Turning to hand only. Still consumes Macaw's
                    // left-most trigger instead of forwarding it to a later unit.
                    "Wintergrasp Ghoul" => {}
                    "Timewarped Rylak" => {
                        // On death the source has left a gap. During Rally it is
                        // still immediately before the summon insertion point.
                        let left = i.checked_sub(if rally { 2 } else { 1 });
                        for j in [left, Some(i)].into_iter().flatten() {
                            if let Some(u) = self.units.get(j) {
                                match u.name {
                                    "Moon-Bacon Jazzer" => self.g.1 += m * u.mult(),
                                    "Sanguine Champion" => {
                                        self.g.0 += m * u.mult();
                                        self.g.1 += m * u.mult();
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    "Prickly Piper" => self.g.0 += m,
                    "Timewarped Jazzer" => self.g.1 += 3 * m,
                    "Sanguine Champion" => {
                        self.g.0 += m;
                        self.g.1 += m
                    }
                    "Three Lil' Quilboar" | "Timewarped Lil' Quilboar" => {
                        for k in 0..self.units.len() {
                            if self.units[k].boar {
                                self.play_gems(k, 3 * m, rng)
                            }
                        }
                    }
                    "Scarlet Skull" | "Mummifier" => {
                        let mut eligible: Vec<_> =
                            self.units.iter_mut().filter(|u| u.undead).collect();
                        for _ in 0..m {
                            if eligible.is_empty() {
                                break;
                            }
                            let u = eligible.swap_remove(rng.gen_range(0..eligible.len()));
                            if name == "Scarlet Skull" {
                                u.a += m;
                                u.h += 2 * m;
                                break;
                            } else {
                                u.reborn = true
                            }
                        }
                    }
                    _ if timewarp::deadly(name) => self.rattle(name, &mut i, &c, rally, rng),
                    _ => {}
                }
            }
            self.gifts(&mut i, &c, rng);
            for (gold, count) in c.tags.menace.into_iter().enumerate() {
                if count > 0 {
                    let n = gold as i32 + 1;
                    self.summon(
                        rng,
                        &mut i,
                        Unit {
                            mech: true,
                            ..plain("Microbot", n, n)
                        },
                        3 * i32::from(count),
                    );
                }
            }
            for (gold, count) in c.tags.assemblers.into_iter().enumerate() {
                for _ in 0..count {
                    self.automaton(rng, &mut i, gold == 1, None);
                }
            }
            if let Some(upgrade) = c.tags.cruiser
                && upgrade.death > 0
                && let Some(left) = self.units.first_mut()
            {
                left.a += upgrade.death;
                left.h += upgrade.death;
            }
            if c.tags.sacrifice {
                let hp = c.last_health.max(c.h).max(1);
                self.record("Sacrifice", || {
                    format!("{} · +{}/+{} to other minions", c.name, c.a, hp)
                });
                for u in self.units.iter_mut().filter(|u| u.serial != c.serial) {
                    u.a = u.a.saturating_add(c.a);
                    u.h = u.h.saturating_add(hp);
                }
            }
            if c.tags.earth > 0 {
                let stone = Unit {
                    elemental: true,
                    ..plain("Stone Elemental", 1, 1)
                };
                self.summon(rng, &mut i, stone, i32::from(c.tags.earth))
            }
            if c.tags.golem {
                self.summon(rng, &mut i, plain("Golem", c.a, c.last_health.max(1)), 1);
            }
            if c.rituals > 0 {
                self.summon(
                    rng,
                    &mut i,
                    Unit {
                        undead: true,
                        ..plain("Skeleton", 1, 1)
                    },
                    i32::from(c.rituals),
                );
            }
            if runs {
                self.rattled()
            }
        }
        if c.reborn {
            self.record("Reborn", || {
                if self.units.len() < 7 {
                    c.name.into()
                } else {
                    format!("{} · board full", c.name)
                }
            });
            self.return_one(&mut i, c, false, rng);
        }
    }
    fn return_one(&mut self, slot: &mut usize, c: Unit<'a>, redemption: bool, rng: &mut StdRng) {
        let fits = self.units.len() < 7;
        if c.tags.rebuilt && !redemption {
            let mut whole = self.exact(c);
            // Everything it lost in this fight comes back.
            whole.h += whole.lost;
            (whole.lost, whole.reborn) = (0, false);
            self.summon(rng, slot, whole, 1);
            return self.returned();
        }
        let mut fresh = c.plain_copy();
        fresh.h = 1;
        fresh.reborn &= redemption;
        if c.name == "Ancestral Automaton" {
            fresh.a += 4 * self.automata * c.mult();
            fresh.h += 2 * self.automata * c.mult();
        }
        self.summon(rng, slot, fresh, 1);
        if fits && !redemption {
            self.returned()
        }
    }
    fn after_hit(&mut self, i: usize, shield: bool, health: i32, rng: &mut StdRng) {
        let source = self.units[i];
        if source.name == "Timewarped Chimera" && source.h < health {
            for _ in 0..source.mult() {
                for k in self.type_targets(rng) {
                    if self.units[k].h > 0 {
                        self.units[k].a += 2;
                        self.units[k].h += 1;
                        self.units[k].keep(2, 1);
                    }
                }
            }
        }
        let hit = &mut self.units[i];
        if hit.h < health && hit.name == "Timewarped Piper" && hit.piper_hits < 3 {
            self.g.0 += hit.mult();
            hit.piper_hits += 1;
        }
        if hit.h < health && hit.name == "Very Hungry Winterfinner" {
            self.note(source, Cue::Hurt)
        }
        self.struck(i, source.h < health);
        if !shield || self.units[i].shield {
            return;
        }
        self.notice("Light Generator", Cue::ShieldLost);
        self.record("Shield lost", || source.name.into());
        let (a, h) = self
            .units
            .iter()
            .filter(|u| u.name == "Hammer Hero" && u.h > 0)
            .filter_map(|u| u.script)
            .fold((0, 0), |(a, h), (x, y)| (a + x, h + y));
        if a > 0 || h > 0 {
            for u in self.units.iter_mut().filter(|u| u.h > 0) {
                u.a += a;
                u.h += h;
            }
        }
        self.exposed(i)
    }
    fn resolve_fallen(&mut self, rng: &mut StdRng) {
        // Preserve a living next attacker when a casualty to its left is
        // replaced in the same batch. Its old slot can briefly equal cursor.
        let next = self
            .units
            .get(self.cursor)
            .filter(|u| u.h > 0)
            .map(|u| u.serial);
        // Clear every simultaneous casualty before filling any gaps.
        let mut fallen = vec![];
        for k in (0..self.units.len()).rev() {
            if self.units[k].h <= 0 {
                if k < self.cursor {
                    self.cursor -= 1;
                }
                fallen.push((k, self.units.remove(k)));
            }
        }
        // Kangor and deity triggers can see every casualty in this damage batch.
        for &(_, c) in fallen.iter().rev() {
            self.remember_death(c);
        }
        let mut offset = 0;
        for (removed, (k, c)) in fallen.into_iter().rev().enumerate() {
            let before = self.units.len();
            let waiting = self.immediate_attacks.len();
            self.death_effects(k - removed + offset, c, rng);
            // Onyxia appends her Whelp on the right, outside the death slot.
            offset += self.units.len() - before - (self.immediate_attacks.len() - waiting);
        }
        if let Some(slot) = next.and_then(|id| self.slot(id)) {
            self.cursor = slot;
        }
    }
    fn effect_damage(&mut self, targets: &[usize], amount: i32, rng: &mut StdRng) {
        let mut hit = vec![];
        for &k in targets {
            let u = &mut self.units[k];
            hit.push((k, u.shield, u.h));
            Unit {
                a: amount,
                ..Default::default()
            }
            .hit(u);
        }
        for (k, shield, h) in hit {
            self.after_hit(k, shield, h, rng);
        }
    }
    // Resolve damage triggered by deaths before the next attacker is chosen.
    fn fire(&mut self, other: &mut Self, rng: &mut StdRng) {
        while let Some(event) = self.damage.pop_front() {
            if other.units.is_empty() {
                self.damage.clear();
                break;
            }
            let k = if !matches!(event.source, DamageSource::Baneling) {
                let hp = other.units.iter().map(|u| u.h).max().unwrap();
                let choices = other.units.iter().enumerate().filter(|(_, u)| u.h == hp);
                let n = choices.clone().count();
                choices.into_iter().nth(rng.gen_range(0..n)).unwrap().0
            } else {
                rng.gen_range(0..other.units.len())
            };
            let target = other.units[k];
            self.record("Effect", || {
                format!(
                    "{} → {} · {} damage{}",
                    match event.source {
                        DamageSource::Baneling => "Baneling",
                        DamageSource::Warden => "Merciless Warden",
                        DamageSource::Battlecruiser => "Battlecruiser",
                        DamageSource::Ragnaros => "Timewarped Ragnaros",
                    },
                    target.name,
                    event.amount,
                    if target.shield { " · shield" } else { "" }
                )
            });
            other.effect_damage(&[k], event.amount, rng);
            if target.name == "Leeroy the Reckless"
                && other.units[k].h <= 0
                && let Some(actor) = self.slot(event.actor)
            {
                self.units[actor].h = 0;
                self.resolve_fallen(rng);
            }
            other.resolve_fallen(rng);
        }
    }
    // Complete chains of damage before advancing to the next strike.
    fn settle(&mut self, other: &mut Self, rng: &mut StdRng) {
        while !self.damage.is_empty() || !other.damage.is_empty() {
            self.fire(other, rng);
            other.fire(self, rng);
        }
    }
    fn bombs(&mut self, other: &mut Self, rng: &mut StdRng) {
        // Captured boards already include start-of-combat damage.
        for u in &self.units {
            if !u.opened
                && let Some(v) = u.tags.cruiser
                && v.shot > 0
            {
                for _ in 0..1 + usize::from(v.twice) {
                    self.damage.push_back(DamageEvent {
                        source: DamageSource::Battlecruiser,
                        actor: u.serial,
                        amount: v.shot,
                    });
                }
            }
        }
        if self.warped {
            self.barrage(other, rng)
        }
        if !self.damage.is_empty() {
            self.fire(other, rng);
        }
        if !self
            .units
            .iter()
            .any(|u| u.name == "Boom-in-a-Box" && !u.opened)
        {
            return;
        }
        for i in 0..self.units.len() {
            let source = self.units[i];
            if source.name != "Boom-in-a-Box" || source.opened {
                continue;
            }
            for _ in 0..source.mult() {
                let allies: Vec<_> = (0..self.units.len()).filter(|k| *k != i).collect();
                self.effect_damage(&allies, 3, rng);
                other.effect_damage(&(0..other.units.len()).collect::<Vec<_>>(), 3, rng);
            }
        }
        self.resolve_fallen(rng);
        other.resolve_fallen(rng);
    }
    // Resolve attacks on a chosen target, including immediate Golem attacks
    // which must neither reroll Taunt nor spend the next regular attack.
    fn exchange(&mut self, i: usize, other: &mut Self, j: usize, rng: &mut StdRng) -> (bool, bool) {
        let name = self.units[i].name;
        other.brace(j);
        self.record("Strike", || {
            format!(
                "{} {}/{} → {} {}/{}",
                name,
                self.units[i].a,
                self.units[i].h,
                other.units[j].name,
                other.units[j].a,
                other.units[j].h
            )
        });
        if matches!(other.units[j].name, "Nonchalant Napper" | "Imp-erial") {
            other.note(other.units[j], Cue::Attacked)
        }
        if other.units[j].name == "Defense Mechanism" {
            let mut eligible = (0..other.units.len())
                .filter(|&k| k != j && !other.units[k].shield)
                .collect::<Vec<_>>();
            for _ in 0..other.units[j].mult() {
                if eligible.is_empty() {
                    break;
                }
                let k = eligible.swap_remove(rng.gen_range(0..eligible.len()));
                other.units[k].shield = true;
            }
        }
        let cleave = cleaves(name);
        let mut splash = Vec::new();
        let a = &mut self.units[i];
        let d = &mut other.units[j];
        let before_a = (a.shield, a.h);
        let before_d = (d.shield, d.h);
        let damage = a.strike(d);
        if !a.attack_immune {
            d.hit(a);
        }
        if a.h <= 0 && a.name == "Leeroy the Reckless" {
            d.h = 0
        }
        if d.h <= 0 && d.name == "Leeroy the Reckless" {
            a.h = 0
        }
        let killed = d.h <= 0;
        let spill = if name == "Wildfire Elemental" && killed && !before_d.0 {
            (damage - before_d.1).max(0)
        } else {
            0
        };
        if cleave || spill > 0 {
            let mut neighbors = [
                j.checked_sub(1),
                (j + 1 < other.units.len()).then_some(j + 1),
            ];
            if spill > 0 && !a.gold && neighbors.iter().all(Option::is_some) {
                neighbors[rng.gen_range(0..2)] = None;
            }
            for k in neighbors.into_iter().flatten() {
                if let Some(v) = other.units.get_mut(k) {
                    splash.push((k, v.shield, v.h));
                    if spill > 0 {
                        Unit {
                            a: spill,
                            ..Default::default()
                        }
                        .hit(v);
                    } else {
                        a.hit(v);
                    }
                    if v.h <= 0 && v.name == "Leeroy the Reckless" {
                        a.h = 0;
                    }
                }
            }
        }
        let dead = a.h <= 0;
        let also = splash.iter().filter(|x| other.units[x.0].h <= 0).count();
        self.glory(i, usize::from(killed) + also);
        other.glory(j, usize::from(dead));
        self.slew(i, usize::from(killed) + also, true);
        other.slew(j, usize::from(dead), false);
        self.after_hit(i, before_a.0, before_a.1, rng);
        other.after_hit(j, before_d.0, before_d.1, rng);
        for (k, shield, hp) in splash {
            other.after_hit(k, shield, hp, rng);
        }
        if dead {
            let c = self.units.remove(i);
            self.casualty(i, c, rng)
        }
        if killed || cleave || spill > 0 {
            other.resolve_fallen(rng);
        }
        (dead, killed)
    }
    fn attacked(&mut self, j: usize, rng: &mut StdRng) {
        if self.secrets.is_empty() {
            return;
        }
        for trap in std::mem::take(&mut self.secrets) {
            if trap == Trap::Redemption {
                self.secrets.push(trap);
                continue;
            }
            if trap == Trap::Shield {
                if self.units[j].shield {
                    self.secrets.push(trap);
                } else {
                    self.record("Secret", || {
                        format!("Autodefense Matrix → {}", self.units[j].name)
                    });
                    self.units[j].shield = true;
                }
                continue;
            }
            if self.units.len() >= 7 {
                self.secrets.push(trap);
                continue;
            }
            self.record("Secret", || {
                format!(
                    "{} → {}",
                    match trap {
                        Trap::Pack => "Pack Tactics",
                        Trap::Copy => "Copy",
                        Trap::Snake => "Snake Trap",
                        Trap::Cobra | Trap::RebornCobra => "Venomstrike Trap",
                        Trap::Shield | Trap::Redemption => unreachable!(),
                    },
                    self.units[j].name
                )
            });
            let mut copy = self.units[j];
            let mut slot = self.units.len();
            match trap {
                Trap::Pack => {
                    copy.a = 3;
                    copy.h = 3;
                }
                Trap::Copy => {}
                Trap::Snake | Trap::Cobra | Trap::RebornCobra => {
                    let cobra = trap != Trap::Snake;
                    copy = Unit {
                        name: if cobra { "Cobra" } else { "Snake" },
                        a: if cobra { 2 } else { 1 },
                        h: if cobra { 3 } else { 1 },
                        base_health: if cobra { 3 } else { 1 },
                        base: if cobra { 2 } else { 1 },
                        beast: true,
                        tribes: 1,
                        poison: cobra,
                        reborn: trap == Trap::RebornCobra,
                        ..Default::default()
                    };
                }
                Trap::Shield | Trap::Redemption => unreachable!(),
            }
            if trap == Trap::Copy {
                copy = self.exact(copy)
            }
            self.summon(
                rng,
                &mut slot,
                copy,
                if trap == Trap::Snake { 3 } else { 1 },
            );
        }
    }
    /// What a Rally does for the attacker in slot `i`, which may have borrowed it.
    fn rally(
        &mut self,
        source: Unit<'a>,
        i: usize,
        other: &mut Side<'a>,
        j: usize,
        rng: &mut StdRng,
    ) {
        if source.rally {
            let serial = self.units[i].serial;
            self.note(Unit { serial, ..source }, Cue::Rallies)
        }
        let m = source.mult();
        match source.name {
            "C'Thrax Wrecker" => self.wrecker(m),
            "The Last One Standing" => {
                for _ in 0..m {
                    let (a, h) = self.units[i].script.unwrap_or((8, 8));
                    for k in self.type_targets(rng) {
                        self.units[k].a += a;
                        self.units[k].h += h;
                        self.units[k].keep(a, h);
                    }
                    self.units[i].script = Some((a + 1, h + 1));
                }
            }
            "Heroic Underdog" => self.units[i].a += other.units[j].a * m,
            "Sin'dorei Straight Shot" => {
                other.units[j].taunt = false;
                other.units[j].resilient = false;
                other.units[j].reborn = false
            }
            "Sanguine Refiner" => {
                self.g.0 += m;
                self.g.1 += m
            }
            "Tusked Camper" => self.units[i].gem(self.g, m),
            "Razorfen Vineweaver" => {
                self.units[i].gem(self.g, 4 * m);
                self.units[i].keep(self.g.0 * 4 * m, self.g.1 * 4 * m)
            }
            "Bonker" | "Timewarped Bonker" => {
                for k in 0..self.units.len() {
                    if k == i {
                        continue;
                    }
                    if source.name == "Bonker" {
                        self.play_gems(k, m, rng);
                        continue;
                    }
                    self.play_gems(k, 2 * m, rng);
                    self.units[k].keep(self.g.0 * 2 * m, self.g.1 * 2 * m)
                }
            }
            name => self.cheer(name, m, i, rng),
        }
    }
    fn attack(&mut self, other: &mut Side<'a>, rng: &mut StdRng) {
        let len = self.units.len();
        let Some(i) = (0..len)
            .map(|offset| (self.cursor + offset) % len)
            .find(|&i| self.units[i].a > 0)
        else {
            return;
        };
        if other.units.iter().all(|u| u.stealth) {
            return;
        }
        self.cursor = i;
        let attacker = self.units[i].serial;
        for _ in 0..if self.units[i].wind { 2 } else { 1 } {
            let Some(i) = self.slot(attacker) else { return };
            self.cursor = i;
            let taunts = other.units.iter().any(|u| !u.stealth && u.taunt);
            let visible = other
                .units
                .iter()
                .enumerate()
                .filter(|(_, u)| !u.stealth && (!taunts || u.taunt));
            let count = visible.clone().count();
            if count == 0 {
                break;
            }
            let j = visible.clone().nth(rng.gen_range(0..count)).unwrap().0;
            other.attacked(j, rng);
            self.units[i].stealth = false;
            let target = other.units[j].serial;
            let greenskeeper = self.units[self.cursor].name == "Timewarped Greenskeeper";
            if greenskeeper || self.units[self.cursor].name == "Monstrous Macaw" {
                for _ in 0..self.units[self.cursor].mult() {
                    if greenskeeper {
                        let brann = 1 + self
                            .units
                            .iter()
                            .filter(|u| u.name == "Brann Bronzebeard")
                            .map(|u| u.mult())
                            .max()
                            .unwrap_or(0);
                        if let Some(u) =
                            self.units.iter().rev().find(|u| {
                                matches!(u.name, "Moon-Bacon Jazzer" | "Sanguine Champion")
                            })
                        {
                            let n = brann * u.mult();
                            self.g.1 += n;
                            if u.name == "Sanguine Champion" {
                                self.g.0 += n;
                            }
                        }
                    }
                    let mut eligible = self
                        .units
                        .iter()
                        .enumerate()
                        .filter(|(j, u)| *j != self.cursor && has_death(u));
                    if let Some((j, _)) = if greenskeeper {
                        eligible.next_back()
                    } else {
                        eligible.next()
                    } {
                        let mut trigger = self.units[j];
                        trigger.reborn = false;
                        self.record("Rally", || {
                            format!("{} → {}", self.units[self.cursor].name, trigger.name)
                        });
                        self.trigger(j + 1, trigger, true, rng);
                        self.settle(other, rng);
                        let Some(pos) = self.slot(attacker) else {
                            return;
                        };
                        self.cursor = pos;
                    }
                }
            }
            let i = self.cursor;
            let Some(j) = other.slot(target) else {
                continue;
            };
            if let Some(l) = &mut self.ledger {
                l.out.attacks += 1
            }
            let m = self.units[i].mult();
            let name = self.units[i].name;
            let rally = self.units[i].tags.cruiser.map_or(0, |v| v.rally);
            if rally > 0 {
                for (k, u) in self.units.iter_mut().enumerate() {
                    if k != i {
                        u.a += rally;
                    }
                }
            }
            if self.units[i].rally || rally > 0 {
                let gems = self
                    .units
                    .iter()
                    .filter(|u| u.name == "Bloodsnout Warlord")
                    .map(|u| 3 * u.mult())
                    .sum::<i32>();
                if gems > 0 {
                    for k in 0..self.units.len() {
                        self.play_gems(k, gems, rng);
                    }
                }
            }
            for _ in 0..1 + self.again() {
                self.rally(self.units[i], i, other, j, rng)
            }
            for k in 0..self.rallies.len() {
                let (to, source) = self.rallies[k];
                if to == attacker {
                    for _ in 0..1 + self.again() {
                        self.rally(source, i, other, j, rng)
                    }
                }
            }
            if name == "Obsidian Ravager" {
                let mut targets = vec![j];
                if j > 0 {
                    targets.push(j - 1);
                }
                if j + 1 < other.units.len() {
                    targets.push(j + 1);
                }
                if m == 1 && targets.len() == 3 {
                    targets.swap_remove(rng.gen_range(1..3));
                }
                self.record("Rally", || {
                    format!(
                        "Obsidian Ravager · {} damage to {} minions",
                        self.units[i].a,
                        targets.len()
                    )
                });
                other.effect_damage(&targets, self.units[i].a, rng);
                if targets
                    .iter()
                    .any(|&k| other.units[k].h <= 0 && other.units[k].name == "Leeroy the Reckless")
                {
                    let c = self.units.remove(i);
                    self.casualty(i, c, rng);
                    other.resolve_fallen(rng);
                    return;
                }
                other.resolve_fallen(rng);
                other.settle(self, rng);
            }
            if name == "Jailbird Juggernaut" {
                let golem = Unit {
                    name: "Golem",
                    a: self.units[i].a * m,
                    h: self.units[i].h * m,
                    tier: 1,
                    ..Default::default()
                };
                let mut slot = i + 1;
                self.summon(rng, &mut slot, golem, 1);
                if slot > i + 1 {
                    self.exchange(i + 1, other, j, rng);
                    self.settle(other, rng);
                }
            }
            // Damage may have killed either participant, moved a neighbor,
            // or placed a Reborn copy into the old slot.
            let Some(i) = self.slot(attacker) else { return };
            self.cursor = i;
            let Some(j) = other.slot(target) else {
                continue;
            };
            self.exchange(i, other, j, rng);
            self.settle(other, rng);
        }
        if let Some(i) = self.slot(attacker) {
            self.cursor = i + 1;
        }
    }
}
// These consume a Rally even when the only reward arrives in hand or
// in a later shop. Leeroy has no killer on a synthetic trigger.
/// Gains the Deathrattles of friendly minions that die before it.
const FISH: &str = "Fish of N'Zoth";
/// Halves that do nothing in a fight, or only what this file does for them:
/// Risen Rider, Foul Egg, Wailing Banshee, Shade of Naxxramas, Sunborne
/// Val'kyr, Gilded Gargoyle and Fallen Sun Cleric.
const HALVES: [i32; 7] = [95246, 99116, 99117, 99160, 99161, 99200, 99578];
/// The other half of a minion that Professor Putricide put together.
fn half<'a>(c: &Card, cat: &'a Catalog) -> Option<&'a Def> {
    cat.cards.get(cat.by_db.get(&c.combat.half?)?)
}
fn off_board_death(name: &str) -> bool {
    timewarp::off_board(name)
        || matches!(
            name,
            "Flying Monkey"
                | "Leeroy the Reckless"
                | "Scrap Scraper"
                | "Champion of Sargeras"
                | "Gormling Gourmet"
                | "Firescale Hoarder"
                | "Shadowdancer"
                | "Divine Sparkbot"
                | "Shipwrecked Rascal"
                | "Highkeeper Ra"
                | "Draconic Warden"
                | "Waveling"
                | "Deepwater Chieftain"
                | "Bristleback Bully"
                | "Leyline Surfacer"
                | "Locked-up Mutineer"
                | "Trapped Clapper"
                | "Imp-lusionist"
                | "Rescue Bot"
                | "Effusive Dancer"
                | "Timeless Mount"
                | "Ominous Ooze"
                | "Shifty Snake"
                | "Wheeled Crewmate"
                | "Feisty Freshwater"
                | "Generous Geomancer"
                | "Gentle Djinni"
                | "Timewarped Scrapsmith"
                | "Timewarped Thunder Knight"
                | "Timewarped Pillager"
                | "Kil'rek"
                | "Timewarped Busker"
                | "Timewarped Cub"
                | "Timewarped Mount"
                | "Timewarped Kil'rek"
                | "Gilded Gargoyle"
                | "Timewarped Breakout"
                | "Wintergrasp Ghoul"
        )
}
fn scripted_death(name: &str) -> bool {
    off_board_death(name)
        || timewarp::deadly(name)
        || matches!(
            name,
            "U'cha the Mighty"
                | "Auto Assembler"
                | "Sewer Lord"
                | "Sewer Rat"
                | "Sneed's New Shredder"
                | "Manasaber"
                | "Handless Forsaken"
                | "Harmless Bonehead"
                | "Cord Puller"
                | "Replicating Menace"
                | "Underrot Spawn"
                | "Underrot Infestor"
                | "Plaguerunner"
                | "Goldrinn, the Great Wolf"
                | "Timewarped Rylak"
                | "Land Upheaver"
                | "C'Thrax Wrecker"
                | "Drifting Sacrifice"
                | "Timewarped Converter"
                | "Kangor's Apprentice"
                | "Timewarped Tide Razor"
                | "Ghastcoiler"
                | "Deathly Striker"
                | "Stitched Salvager"
                | "Prickly Piper"
                | "Timewarped Jazzer"
                | "Sanguine Champion"
                | "Three Lil' Quilboar"
                | "Timewarped Lil' Quilboar"
                | "Y'Shaarj"
                | "N'Zoth"
                | "Wailing Banshee"
                | "Timewarped Festergut"
                | "Festergut"
                | "Foul Egg"
                | "Baneling"
                | "Scarlet Skull"
                | "Mummifier"
        )
}
fn has_death(u: &Unit) -> bool {
    own_death(u) || u.taught
}
/// A Deathrattle that the minion itself carries.
fn own_death(u: &Unit) -> bool {
    scripted_death(u.name)
        || u.rituals > 0
        || u.tags.menace != [0, 0]
        || u.tags.assemblers != [0, 0]
        || u.tags.cruiser.is_some_and(|v| v.death > 0)
        || u.tags.sacrifice
        || u.tags.golem
        || u.tags.earth > 0
        || u.half.is_some_and(scripted_death)
        || u.frogs != [0, 0]
        || u.nightmares != [0, 0]
}
fn unsupported_hand(hand: &[Card]) -> bool {
    unsupported(hand).next().is_some()
}
fn unknown_death(c: &Card) -> bool {
    c.deathrattle
        && !scripted_death(&c.name)
        && c.rituals.unwrap_or(0) == 0
        && c.combat.menace == [0, 0]
        && c.combat.assemblers == [0, 0]
        && c.combat.cruiser.is_none_or(|v| v.death <= 0)
        && !c.combat.sacrifice
        && !c.combat.golem
        && c.combat.earth == 0
        && c.combat.half.is_none()
}
pub fn unsupported(cards: &[Card]) -> impl Iterator<Item = &str> {
    // A casualty can expose a different neighbor. Restrict the whole board
    // to known non-Battlecries and modeled Battlecries.
    let unknown_rylak = cards.iter().any(|c| {
        c.battlecry != Some(false)
            && !off_board_death(&c.name)
            && !matches!(
                c.name.as_str(),
                "Timewarped Rylak"
                    | "Sanguine Refiner"
                    | "Geomagus Roogug"
                    | "Dauntless Adventurer"
                    | "Sanguine Champion"
                    | "Moon-Bacon Jazzer"
                    | "Prickly Piper"
                    | "Monstrous Macaw"
                    | "Imp-erial"
                    | "Titus Rivendare"
            )
    });
    let count_known = cards.iter().any(|c| c.automaton_count.is_some());
    let multiple_salvagers = cards
        .iter()
        .filter(|c| c.name == "Stitched Salvager")
        .count()
        > 1;

    cards
        .iter()
        .filter(move |c| match c.name.as_str() {
            _ if c.shredder() => c
                .shredder_hand
                .as_ref()
                .is_none_or(|hand| hand.iter().any(Card::shredder) || unsupported_hand(hand)),
            _ if c.rituals.is_some_and(|n| n > 100) => true,
            "Fire-forged Evoker" => !c.after_opening && c.script_stats.is_none(),
            "U'cha the Mighty" | "Hammer Hero" => c.script_stats.is_none(),
            _ if c.combat.cruiser.is_some_and(|v| {
                v.rally < 0 || v.death < 0 || (!c.after_opening && v.shot < 0)
            }) =>
            {
                true
            }
            _ if unknown_death(c) || timewarp::unknown(c) => true,
            _ if c.combat.half.is_some_and(|n| !HALVES.contains(&n)) => true,
            "Incorporeal Corporal" | "Arms Dealer" | "Flesheating Ghoul" | "Festeroot Hulk" => true,
            _ if c.combat.assemblers != [0, 0] && !count_known => true,
            "Prototype Builder" => {
                c.combat.builder_ready.is_none()
                    || (c.combat.builder_ready == Some(true) && !count_known)
            }
            "Timewarped Greenskeeper" => cards.iter().any(|v| {
                v.name != "Timewarped Greenskeeper"
                    && v.battlecry != Some(false)
                    && !matches!(v.name.as_str(), "Sanguine Champion" | "Moon-Bacon Jazzer")
            }),
            "Timewarped Festergut" | "Festergut" => true,
            "Land Upheaver" | "Tainted Tormentor" | "Timewarped Converter" => {
                c.script_stats.is_none()
            }

            "Auto Assembler" => !count_known,
            "Choral Mrrrglr" | "Costume Enthusiast" => {
                !c.after_opening && c.shredder_hand.is_none()
            }
            "Sandy" => !c.after_opening,
            "Timewarped Rylak" => unknown_rylak,
            "Stitched Salvager" => c.after_opening || multiple_salvagers,

            _ => false,
        })
        .map(|c| c.name.as_str())
}
/// Overflow buffs from additional summons are not reconstructible from the board alone.
#[derive(Clone, Copy, PartialEq)]
enum Trap {
    Redemption,
    Pack,
    Copy,
    Snake,
    Cobra,
    RebornCobra,
    Shield,
}
fn trap(key: &str) -> Option<(Trap, &'static str)> {
    Some(match key {
        "TB_Bacon_Secrets_10" => (Trap::Redemption, "Redemption"),
        "TB_Bacon_Secrets_15" => (Trap::Pack, "Pack Tactics"),
        "TB_Bacon_Secrets_15b" => (Trap::Copy, "Better Pack Tactics"),
        "TB_Bacon_Secrets_04" => (Trap::Copy, "Splitting Image"),
        "TB_Bacon_Secrets_02" => (Trap::Snake, "Snake Trap"),
        "TB_Bacon_Secrets_01" => (Trap::Cobra, "Venomstrike Trap"),
        "TB_Bacon_Secrets_01b" => (Trap::RebornCobra, "Better Venomstrike Trap"),
        "TB_Bacon_Secrets_07" => (Trap::Shield, "Autodefense Matrix"),
        _ => return None,
    })
}
pub fn secret_name(key: &str) -> &'static str {
    trap(key).map_or("Unmodeled secret", |v| v.1)
}
fn traps(keys: &[String]) -> Vec<Trap> {
    keys.iter().filter_map(|k| trap(k).map(|v| v.0)).collect()
}
pub fn wave_blockers(s: &crate::log::Seen) -> impl Iterator<Item = &str> {
    let whelps = s.hero.split_whitespace().last() == Some("Onyxia");
    let issue = if s
        .deity
        .is_some_and(|d| d.name().is_none() || d.health <= 0 || !(0..=4).contains(&d.remaining))
    {
        Some("Unknown Deity stats")
    } else if s.secrets.iter().any(|k| trap(k).is_none()) {
        Some("Unknown or unsupported secret")
    } else if whelps && s.whelp.is_none() {
        Some("Onyxia · unknown Whelp stats")
    } else if s.power == Some(FightPower::Shot) {
        Some("Tavish · unknown minion to fire")
    } else if s.power == Some(FightPower::Tentacle(0)) {
        Some("Ozumat · unknown Tentacle size")
    } else if whelps
        && s.board.iter().any(|c| c.name == "Catacomb Crasher")
        && (!s.board.iter().any(|c| c.undead_bonus.is_some())
            || s.board
                .iter()
                .any(|c| c.name == "Wintergrasp Ghoul" && c.rituals.is_none()))
    {
        Some("Onyxia · Catacomb Crasher overflow")
    } else {
        None
    };
    unsupported(&s.board)
        .filter(|&name| {
            s.creation.is_none() || !matches!(name, "Timewarped Festergut" | "Festergut")
        })
        .chain(
            s.reanimation
                .as_deref()
                .into_iter()
                .flat_map(|c| unsupported(std::slice::from_ref(c))),
        )
        .chain(issue)
}
/// Attribute an unavailable wave to the missing input on the actual board.
pub fn wave_issue(w: &crate::log::Wave) -> Option<String> {
    for side in [&w.left, &w.right] {
        if let Some(name) = wave_blockers(side).next() {
            if let Some(c) = side
                .board
                .iter()
                .find(|c| c.name == name && unsupported(std::slice::from_ref(c)).next().is_some())
            {
                if c.combat.assemblers != [0, 0] && c.automaton_count.is_none() {
                    return Some(format!(
                        "{name} · Automaton count unknown for attached Auto Assembler"
                    ));
                }
                if unknown_death(c) && name != "Timewarped Festergut" {
                    return Some(format!("{name} · unidentified Deathrattle"));
                }
            }
            return Some(blocker_detail(name));
        }
    }
    None
}
pub fn team_blocker(boards: [&crate::log::Seen; 4], known_order: bool) -> Option<&str> {
    boards.into_iter().enumerate().find_map(|(i, b)| {
        wave_blockers(b).find(|&name| {
            // Recruit projections have a teammate to copy. A standalone wave doesn't.
            name != "Sandy"
                || known_order
                || i >= 2
                || boards[i ^ 1].board.is_empty()
                || boards[i ^ 1].board.iter().any(|u| u.name == "Sandy")
        })
    })
}
pub fn blocker_detail(name: &str) -> String {
    if name.contains(" · ") || name == "Missing board" {
        return name.into();
    }
    let message = match name {
        "Sandy" => "need the partner's board",
        "Sneed's New Shredder" => "hand summon unknown",
        "Choral Mrrrglr" | "Costume Enthusiast" => "hand stats unknown",
        "Timewarped Rylak" => "unknown adjacent Battlecry",
        "Stitched Salvager" => "stored minions unknown",
        "Battlecruiser" => "upgrade values unknown",
        "Timewarped Converter" => "Deity buff unknown",
        "Auto Assembler" => "Automaton count unknown",
        "Timewarped Greenskeeper" => "unmodeled Battlecry",
        "Timewarped Festergut" | "Festergut" => "Undead Creation pool unknown",
        "Prototype Builder" => "summon availability or Automaton count unknown",
        "U'cha the Mighty" | "Hammer Hero" | "Fire-forged Evoker" | "Land Upheaver" => {
            "buff values unknown"
        }
        "Unknown Deity stats" => return name.into(),
        _ if name.starts_with("Onyxia") => return name.to_string(),
        _ => "effect not modeled",
    };
    format!("{name} · {message}")
}
pub fn omitted<'a>(a: &'a [Card], b: &'a [Card]) -> Option<&'a str> {
    unsupported(a).chain(unsupported(b)).next()
}

fn can_attack(a: &Side, b: &Side) -> bool {
    a.units.iter().any(|u| u.a > 0) && b.units.iter().any(|u| !u.stealth)
}
fn fight<'a>(us: &mut Side<'a>, them: &mut Side<'a>, rng: &mut StdRng) {
    // A board can enter multiple Duos waves. Spend its opening attacks once.
    for side in [&mut *us, &mut *them] {
        for u in &mut side.units {
            if std::mem::take(&mut u.tags.wingmen) {
                side.immediate_attacks.push_back(u.serial);
            }
        }
    }
    us.builders(rng);
    them.builders(rng);
    let mut first = if us.units.len() == them.units.len() {
        rng.gen_bool(0.5)
    } else {
        us.units.len() > them.units.len()
    };
    for _ in 0..300 {
        if !us.damage.is_empty() || !them.damage.is_empty() {
            us.settle(them, rng);
            continue;
        }
        us.builders(rng);
        them.builders(rng);
        if us.units.is_empty() || them.units.is_empty() {
            us.immediate_attacks.clear();
            them.immediate_attacks.clear();
            break;
        }
        if !can_attack(us, them) && !can_attack(them, us) {
            break;
        }
        if !us.immediate_attacks.is_empty() {
            us.immediate(them, rng);
            continue;
        }
        if !them.immediate_attacks.is_empty() {
            them.immediate(us, rng);
            continue;
        }
        if first {
            us.attack(them, rng)
        } else {
            them.attack(us, rng)
        }
        first = !first;
    }
}

#[derive(Default, Debug)]
pub struct Estimate {
    pub odds: [i32; 3],
    pub damage: f64,
    pub lethal: i32,
    pub samples: i32,
    // Wave ties split into simultaneous elimination and surviving stalemates.
    pub stalled: i32,
}
fn trial_rng(samples: i32, i: i32) -> StdRng {
    StdRng::seed_from_u64(samples as u64 * 1000 + i as u64)
}
fn trials(
    samples: i32,
    hp: i32,
    cap: i32,
    run: impl Fn(&mut StdRng, i32) -> (bool, bool, i32) + Sync,
) -> Estimate {
    use rayon::prelude::*;
    let samples = samples.max(1);
    let trial = |i: i32| {
        let mut rng = trial_rng(samples, i);
        let (a, b, d) = run(&mut rng, i);
        let loss = !a && b;
        let hit = if !loss {
            0
        } else if cap > 0 {
            d.min(cap)
        } else {
            d
        };
        [
            i32::from(a && !b),
            i32::from(loss),
            hit,
            i32::from(hp > 0 && hit >= hp),
            i32::from(a && b),
        ]
    };
    let sum = |a: [i32; 5], b: [i32; 5]| std::array::from_fn(|i| a[i] + b[i]);
    let n = samples;
    let totals = if n >= 320 {
        (0..n)
            .into_par_iter()
            .with_min_len(96)
            .map(trial)
            .reduce(|| [0; 5], sum)
    } else {
        (0..n).map(trial).fold([0; 5], sum)
    };
    let pct = |x: i32| (x * 100 + n / 2) / n;
    // Apportion all three bins together. Independent rounding used to
    // show phantom ties or hide a rare but actually sampled result.
    let counts = [totals[0], n - totals[0] - totals[1], totals[1]];
    let mut odds = counts.map(|c| if c == 0 { 0 } else { (c * 100 / n).max(1) });
    while odds.iter().sum::<i32>() != 100 {
        let step = (100 - odds.iter().sum::<i32>()).signum();
        let k = (0..3)
            .filter(|&k| counts[k] > 0 && (step > 0 || odds[k] > 1))
            .max_by_key(|&k| step * (counts[k] * 100 - odds[k] * n))
            .unwrap();
        odds[k] += step;
    }
    Estimate {
        odds,
        damage: totals[2] as f64 / n as f64,
        lethal: pct(totals[3]),
        samples: n,
        stalled: totals[4],
    }
}
pub fn odds(a: &[Card], b: &[Card], cat: &Catalog, g: (Gems, Gems), samples: i32) -> [i32; 3] {
    wave_odds(a, b, cat, g, samples, (None, None))
}
pub fn captured_odds(w: &crate::log::Wave, cat: &Catalog, n: i32) -> Option<[i32; 3]> {
    captured_estimate(w, cat, n).map(|e| e.odds)
}
pub(crate) fn captured_estimate(w: &crate::log::Wave, cat: &Catalog, n: i32) -> Option<Estimate> {
    let (a, b) = (&w.left, &w.right);
    if a.board.is_empty()
        || b.board.is_empty()
        || wave_blockers(a).chain(wave_blockers(b)).next().is_some()
    {
        return None;
    }
    Some(wave_estimate(
        &a.board,
        &b.board,
        cat,
        (a.gems, b.gems),
        n,
        (Some(a), Some(b)),
    ))
}
pub(crate) fn wave_odds(
    a: &[Card],
    b: &[Card],
    cat: &Catalog,
    g: (Gems, Gems),
    samples: i32,
    boards: (Option<&crate::log::Seen>, Option<&crate::log::Seen>),
) -> [i32; 3] {
    wave_estimate(a, b, cat, g, samples, boards).odds
}
fn wave_estimate(
    a: &[Card],
    b: &[Card],
    cat: &Catalog,
    g: (Gems, Gems),
    samples: i32,
    boards: (Option<&crate::log::Seen>, Option<&crate::log::Seen>),
) -> Estimate {
    let mut base = Side::new(a, cat, g.0);
    let mut rival = Side::new(b, cat, g.1);
    for (side, seen) in [(&mut base, boards.0), (&mut rival, boards.1)] {
        if let Some(b) = seen {
            side.load_effects(b, cat);
        }
    }
    trials(samples, 0, 0, |rng, _| {
        let (mut us, mut them) = (base.clone(), rival.clone());
        them.grow(rng);
        run_wave(&mut us, &mut them, rng);
        let both_alive = !us.units.is_empty() && !them.units.is_empty();
        // A simulation that hit its attack limit cannot prove a handoff.
        if both_alive && (can_attack(&us, &them) || can_attack(&them, &us)) {
            return (false, false, 0);
        }
        (!us.units.is_empty(), !them.units.is_empty(), 0)
    })
}

fn run_wave<'a>(us: &mut Side<'a>, them: &mut Side<'a>, rng: &mut StdRng) {
    us.start(rng);
    us.bombs(them, rng);
    fight(us, them, rng);
}

#[derive(Clone)]
pub struct ExampleFight {
    pub events: Vec<CombatEvent>,
    pub outcome: &'static str,
}

/// Re-run one of the actual 320 wave trials without retaining a trace for
/// any other simulation. Trace collection must never consume randomness.
pub fn example_fight(w: &crate::log::Wave, cat: &Catalog, trial: usize) -> Option<ExampleFight> {
    if trial >= 320
        || w.left.board.is_empty()
        || w.right.board.is_empty()
        || wave_blockers(&w.left)
            .chain(wave_blockers(&w.right))
            .next()
            .is_some()
    {
        return None;
    }
    let events = Mutex::new(Vec::new());
    let mut us = Side::from_seen(&w.left, cat);
    let mut them = Side::from_seen(&w.right, cat);
    us.recorder = Some(Recorder {
        friendly: true,
        events: &events,
    });
    them.recorder = Some(Recorder {
        friendly: false,
        events: &events,
    });
    let mut rng = trial_rng(320, trial as i32);
    run_wave(&mut us, &mut them, &mut rng);
    let outcome = match (us.units.is_empty(), them.units.is_empty()) {
        (true, true) => "Tie",
        (false, true) => "Win",
        (true, false) => "Loss",
        _ if !can_attack(&us, &them) && !can_attack(&them, &us) => "Stalemate",
        _ => "Attack limit",
    };
    Some(ExampleFight {
        events: events.into_inner().unwrap(),
        outcome,
    })
}

pub fn solo_forecast(s: &State, enemy: &crate::log::Seen, cat: &Catalog) -> Estimate {
    solo_samples(s, enemy, cat, 800)
}
pub(crate) fn solo_samples(
    s: &State,
    enemy: &crate::log::Seen,
    cat: &Catalog,
    samples: i32,
) -> Estimate {
    let mut us = Side::new(&s.board, cat, s.gems);
    us.deity = s.deity;
    us.tier = s.tavern_tier;
    let them = Side::from_seen(enemy, cat);
    trials(samples, s.hp(), s.damage_cap, |rng, _| {
        let (mut a, mut b) = (us.clone(), them.clone());
        b.grow(rng);
        a.start(rng);
        a.bombs(&mut b, rng);
        fight(&mut a, &mut b, rng);
        (
            !a.units.is_empty(),
            !b.units.is_empty(),
            enemy.tier + b.stars(),
        )
    })
}
/// Use captured opening order in reviews. Average all four leads when scouting.
pub fn duos(boards: [&crate::log::Seen; 4], cat: &Catalog, known_order: bool) -> Option<[i32; 3]> {
    duos_samples(boards, cat, known_order, 400)
}
pub(crate) fn duos_samples(
    boards: [&crate::log::Seen; 4],
    cat: &Catalog,
    known_order: bool,
    samples: i32,
) -> Option<[i32; 3]> {
    team_forecast(boards, cat, known_order, samples, 0, 0).map(|v| v.odds)
}
pub fn team_forecast(
    boards: [&crate::log::Seen; 4],
    cat: &Catalog,
    known_order: bool,
    samples: i32,
    hp: i32,
    cap: i32,
) -> Option<Estimate> {
    if boards.iter().any(|s| s.board.is_empty()) || team_blocker(boards, known_order).is_some() {
        return None;
    }
    let sides = boards.map(|s| Side::from_seen(s, cat));
    Some(trials(samples, hp, cap, |rng, i| {
        let [mut us, mut ally, mut them, mut enemy] = sides.clone();
        for old in [&mut ally, &mut them, &mut enemy] {
            old.grow(rng);
        }
        if !known_order {
            us.copy_partner(&ally, rng);
            ally.copy_partner(&us, rng);
            us.start(rng);
            // Scouted units are marked after_opening. A hypothetical pass is new.
            ally.start(rng);
            if i & 1 != 0 {
                std::mem::swap(&mut us, &mut ally)
            }
            if i & 2 != 0 {
                std::mem::swap(&mut them, &mut enemy)
            }
        }
        // Only replace defeated boards. Survivors retain damage, spent shields and summons.
        for _ in 0..3 {
            if us.units.is_empty() {
                std::mem::swap(&mut us, &mut ally)
            }
            if them.units.is_empty() {
                std::mem::swap(&mut them, &mut enemy)
            }
            if us.units.is_empty() || them.units.is_empty() {
                break;
            }
            if !known_order {
                us.bombs(&mut them, rng);
                for u in &mut us.units {
                    u.opened = true;
                }
            }
            fight(&mut us, &mut them, rng);
            us.pass_deity_buff(&mut ally);
            them.pass_deity_buff(&mut enemy);
            if !us.units.is_empty() && !them.units.is_empty() {
                // A stalled pair (e.g. two sets of 0/1 Cublings) can
                // still hand off to a partner who has not fought yet.
                if can_attack(&us, &them)
                    || can_attack(&them, &us)
                    || (ally.units.is_empty() && enemy.units.is_empty())
                {
                    return (true, true, 0);
                }
                if !ally.units.is_empty() {
                    us.units.clear();
                }
                if !enemy.units.is_empty() {
                    them.units.clear();
                }
            }
        }
        (
            !us.units.is_empty() || !ally.units.is_empty(),
            !them.units.is_empty() || !enemy.units.is_empty(),
            boards[2].tier.max(boards[3].tier) + them.stars() + enemy.stars(),
        )
    }))
}
/// How one simulated fight between two teams ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clash {
    /// Index of the winning team, or nothing after a tie.
    pub winner: Option<usize>,
    /// Damage to the losing team before any cap.
    pub damage: i32,
    /// What each board takes home, listed like the boards themselves.
    pub spoils: [[Spoils; 2]; 2],
}
/// One Duos fight between boards that come straight from the recruit phase.
///
/// Each team lists its boards in fighting order. Scouted boards already show
/// their opening effects, so the forecasts above only open our own side. Here
/// all four boards still have to. Unsupported cards fight without their effect.
pub fn clash(teams: [[&crate::log::Seen; 2]; 2], cat: &Catalog, rng: &mut StdRng) -> Clash {
    let [[mut us, mut ally], [mut them, mut enemy]] =
        teams.map(|t| t.map(|s| Side::from_seen(s, cat)));
    for (n, (a, b)) in [(&mut us, &mut ally), (&mut them, &mut enemy)]
        .into_iter()
        .enumerate()
    {
        a.track(0, cat, &teams[n][0].board);
        b.track(1, cat, &teams[n][1].board);
        a.copy_partner(b, rng);
        b.copy_partner(a, rng);
        a.start(rng);
        b.start(rng)
    }
    for _ in 0..3 {
        if us.units.is_empty() {
            std::mem::swap(&mut us, &mut ally)
        }
        if them.units.is_empty() {
            std::mem::swap(&mut them, &mut enemy)
        }
        if us.units.is_empty() || them.units.is_empty() {
            break;
        }
        if rng.gen_bool(0.5) {
            us.bombs(&mut them, rng);
            them.bombs(&mut us, rng)
        } else {
            them.bombs(&mut us, rng);
            us.bombs(&mut them, rng)
        }
        for u in us.units.iter_mut().chain(&mut them.units) {
            u.opened = true
        }
        fight(&mut us, &mut them, rng);
        us.pass_deity_buff(&mut ally);
        them.pass_deity_buff(&mut enemy);
        if !us.units.is_empty() && !them.units.is_empty() {
            // Nobody can attack. A partner who has not fought yet takes over.
            if ally.units.is_empty() && enemy.units.is_empty() {
                break;
            }
            if !ally.units.is_empty() {
                us.stand_down()
            }
            if !enemy.units.is_empty() {
                them.stand_down()
            }
        }
    }
    let alive = [[&us, &ally], [&them, &enemy]].map(|t| t.iter().any(|s| !s.units.is_empty()));
    let stars = [us.stars() + ally.stars(), them.stars() + enemy.stars()];
    let mut out = Clash::default();
    for (n, side) in [
        (0, &mut us),
        (0, &mut ally),
        (1, &mut them),
        (1, &mut enemy),
    ] {
        if let Some((seat, spoils)) = side.spoils() {
            out.spoils[n][seat] = spoils
        }
    }
    if alive[0] != alive[1] {
        let winner = usize::from(alive[1]);
        let tier = teams[winner].iter().map(|s| s.tier).max().unwrap_or(0);
        out.winner = Some(winner);
        out.damage = tier + stars[winner]
    }
    out
}
pub fn cleaves(name: &str) -> bool {
    matches!(
        name,
        "Blade Collector"
            | "Cave Hydra"
            | "Foe Reaper 4000"
            | "Timewarped Collector"
            | "Timewarped Ultralisk"
    )
}
pub fn splash_attacker(c: &Card) -> bool {
    c.attack > 0 && (cleaves(&c.name) || c.name == "Wildfire Elemental")
}
pub fn position_sensitive(cards: &[Card], cat: &Catalog) -> bool {
    cards.iter().any(|c| {
        cat.description(c).is_some_and(|d| {
            let text = d.text.to_lowercase();
            [
                "adjacent",
                "left-most",
                "right-most",
                "leftmost",
                "rightmost",
                "neighbor",
                "neighbour",
                "to the left",
                "to the right",
            ]
            .iter()
            .any(|s| text.contains(s))
        })
    })
}

/// Keep snapshot order and entity IDs intact when trying a different slot.
pub fn moved(cards: &[Card], from: usize, to: usize) -> Option<Vec<Card>> {
    if from >= cards.len() || to >= cards.len() {
        return None;
    }
    let mut v = cards.to_vec();
    let unit = v.remove(from);
    v.insert(to, unit);
    for (i, c) in v.iter_mut().enumerate() {
        c.zone_position = i as i32 + 1;
    }
    Some(v)
}

pub type Placement = (usize, usize, String);
// Retain the first/last API for callers that cannot display an interior destination.
pub type OrderHint = (usize, bool, String);
pub fn order(a: &[Card], b: &[Card], cat: &Catalog, g: (Gems, Gems)) -> Option<OrderHint> {
    if b.is_empty() || omitted(a, b).is_some() {
        return None;
    }
    search_order(a, cat, "1v1", false, |cards, n| {
        Some(odds(cards, b, cat, g, n))
    })
    .map(|(i, to, msg)| (i, to == 0, msg))
}
pub fn seen_placement(
    a: &crate::log::Seen,
    b: &crate::log::Seen,
    cat: &Catalog,
) -> Option<Placement> {
    if a.board.is_empty()
        || b.board.is_empty()
        || wave_blockers(a).chain(wave_blockers(b)).next().is_some()
    {
        return None;
    }
    search_order(
        &a.board,
        cat,
        "1v1",
        b.board.iter().any(splash_attacker),
        |cards, n| {
            Some(wave_odds(
                cards,
                &b.board,
                cat,
                (a.gems, b.gems),
                n,
                (Some(a), Some(b)),
            ))
        },
    )
}
pub fn placement(a: &[Card], b: &[Card], cat: &Catalog, g: (Gems, Gems)) -> Option<Placement> {
    if b.is_empty() || omitted(a, b).is_some() {
        return None;
    }
    search_order(a, cat, "1v1", b.iter().any(splash_attacker), |cards, n| {
        Some(odds(cards, b, cat, g, n))
    })
}
/// Evaluate hypothetical recruit layouts against recent scouts only. Reapply
/// positional opening bonuses to the candidate layout, never to the recording.
pub(crate) fn live_position(
    s: &State,
    cat: &Catalog,
    us: &crate::log::Seen,
    enemy: &crate::log::Seen,
    partners: Option<(&crate::log::Seen, &crate::log::Seen)>,
) -> Option<Placement> {
    let age = |b: &crate::log::Seen| s.turn - b.turn;
    let mut oldest = age(enemy);
    if !enemy.usable(s.turn)
        || us.board.len() < 2
        || enemy.board.is_empty()
        || s.alternate
        || !s.choices.is_empty()
    {
        return None;
    }
    if let Some((ally, rival)) = partners {
        if [ally, rival]
            .iter()
            .any(|b| !b.usable(s.turn) || b.board.is_empty())
        {
            return None;
        }
        oldest = oldest.max(age(ally)).max(age(rival));
    } else if wave_blockers(us)
        .chain(wave_blockers(enemy))
        .next()
        .is_some()
    {
        return None;
    }
    let wingmen = s
        .hero_power
        .as_ref()
        .is_some_and(|p| p.card_id == "TB_BaconShop_HP_069");
    let eval = |cards: &[Card], n| {
        let mut side = us.clone();
        side.board = cards.to_vec();
        if wingmen {
            let len = side.board.len();
            for (i, c) in side.board.iter_mut().enumerate() {
                if i == 0 || i + 1 == len {
                    c.combat.wingmen = true;
                    c.attack += 2;
                    c.health += 1;
                }
            }
        }
        if let Some((ally, rival)) = partners {
            return team_forecast(
                [&side, ally, enemy, rival],
                cat,
                false,
                n,
                s.hp(),
                s.damage_cap,
            );
        }
        let a = Side::from_seen(&side, cat);
        let b = Side::from_seen(enemy, cat);
        Some(trials(n, s.hp(), s.damage_cap, |rng, _| {
            let (mut a, mut b) = (a.clone(), b.clone());
            b.grow(rng);
            run_wave(&mut a, &mut b, rng);
            (
                !a.units.is_empty(),
                !b.units.is_empty(),
                enemy.tier + b.stars(),
            )
        }))
    };
    let label = if partners.is_some() { "Duos" } else { "1v1" };
    let (from, to, _) = search_order(&us.board, cat, label, true, |cards, n| {
        eval(cards, n).map(|e| e.odds)
    })?;
    let before = eval(&us.board, 600)?;
    let after = eval(&moved(&us.board, from, to)?, 600)?;
    let [w, _, l] = before.odds;
    let [nw, _, nl] = after.odds;
    let tiers = enemy.tier > 0 && partners.is_none_or(|(_, b)| b.tier > 0);
    let damage = tiers && (s.mode == "solo" || partners.is_some());
    if nw < w
        || nl > l
        || (nw - w).max(l - nl) < 6
        || (damage && (after.damage > before.damage + 0.1 || after.lethal > before.lethal))
    {
        return None;
    }
    let odds = if nw - w >= l - nl {
        format!("win {w}→{nw}%")
    } else {
        format!("loss {l}→{nl}%")
    };
    let savings = if damage && before.damage - after.damage >= 0.5 {
        format!(" · ~{:.1} less dmg", before.damage - after.damage)
    } else {
        String::new()
    };
    Some((
        from,
        to,
        format!(
            "{} B{} → B{} · {label} {odds}{savings} · scout T{}",
            us.board[from].name,
            from + 1,
            to + 1,
            s.turn - oldest
        ),
    ))
}

pub fn team_order(boards: [&crate::log::Seen; 4], cat: &Catalog) -> Option<OrderHint> {
    search_team(boards, cat, false).map(|(i, to, msg)| (i, to == 0, msg))
}
pub fn team_placement(boards: [&crate::log::Seen; 4], cat: &Catalog) -> Option<Placement> {
    search_team(
        boards,
        cat,
        boards[2..]
            .iter()
            .any(|s| s.board.iter().any(splash_attacker)),
    )
}
fn search_team(boards: [&crate::log::Seen; 4], cat: &Catalog, wide: bool) -> Option<Placement> {
    search_order(&boards[0].board, cat, "Duos", wide, |cards, n| {
        let us = crate::log::Seen {
            board: cards.to_vec(),
            ..boards[0].clone()
        };
        duos_samples([&us, boards[1], boards[2], boards[3]], cat, false, n)
    })
}

fn search_order(
    a: &[Card],
    cat: &Catalog,
    label: &str,
    wide: bool,
    simulate: impl Fn(&[Card], i32) -> Option<[i32; 3]>,
) -> Option<Placement> {
    if a.len() < 2 || position_sensitive(a, cat) {
        return None;
    }
    let score = |[w, _, l]: [i32; 3]| w - l;
    let base = score(simulate(a, 40)?);
    let mut candidates = vec![];
    for to in 0..a.len() {
        if !wide && to != 0 && to + 1 != a.len() {
            continue;
        }
        for i in 0..a.len() {
            // Swapping two neighbors can be described by moving either card.
            if i == to || (to == i + 1 && (wide || a.len() == 2)) {
                continue;
            }
            let v = moved(a, i, to)?;
            let gain = score(simulate(&v, 40)?) - base;
            if gain >= 10 {
                candidates.push((gain, i, to, v));
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by_key(|x| std::cmp::Reverse(x.0));
    let before = [simulate(a, 160)?, simulate(a, 320)?];
    'candidate: for (_, i, to, v) in candidates.into_iter().take(3) {
        let mut delta = String::new();
        for (n, [w, _, l]) in [160, 320].into_iter().zip(before) {
            let [nw, _, nl] = simulate(&v, n)?;
            if nl > l || nw - nl <= w - l || (l - nl).max(nw - w) < 8 {
                continue 'candidate;
            }
            delta = if l - nl >= nw - w {
                format!("loss {l}% → {nl}%")
            } else {
                format!("win {w}% → {nw}%")
            };
        }
        return Some((
            i,
            to,
            format!(
                "{label} · Move {} B{} → B{} · estimated {delta}",
                a[i].name,
                i + 1,
                to + 1
            ),
        ));
    }
    None
}

pub fn recorded_placement(
    boards: &[crate::log::Seen; 4],
    side: usize,
    cat: &Catalog,
) -> Option<Placement> {
    if side > 1 {
        return None;
    }
    search_order(
        &boards[side].board,
        cat,
        "Recorded Duos",
        true,
        |cards, n| {
            let us = crate::log::Seen {
                board: cards.to_vec(),
                ..boards[side].clone()
            };
            let mut test = boards.each_ref();
            test[side] = &us;
            duos_samples(test, cat, true, n)
        },
    )
}

/// Compare a replay edit against the recorded lead order, including both partners.
pub fn compare_slots(
    boards: &[crate::log::Seen; 4],
    side: usize,
    from: usize,
    to: usize,
    cat: &Catalog,
) -> Option<[[i32; 3]; 2]> {
    if side > 1 || from == to || position_sensitive(&boards[side].board, cat) {
        return None;
    }
    let mut changed = boards.clone();
    changed[side].board = moved(&boards[side].board, from, to)?;
    Some([
        duos_samples(boards.each_ref(), cat, true, 600)?,
        duos_samples(changed.each_ref(), cat, true, 600)?,
    ])
}

#[cfg(test)]
mod trigger_tests {
    use super::*;
    fn body(name: &str, a: i32, h: i32) -> Card {
        Card {
            name: name.into(),
            attack: a,
            health: h,
            ..Default::default()
        }
    }
    #[test]
    fn sacrifice_shares_pre_damage_health_and_macaw_excludes_source() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut c = body("Host", 5, 9);
        c.deathrattle = true;
        c.combat.sacrifice = true;
        let board = [c, body("Friend", 1, 2)];
        assert!(unsupported(&board).next().is_none());
        let mut a = Side::new(&board, &cat, (1, 1));
        a.trigger(1, a.units[0], true, &mut rng);
        assert_eq!((a.units[0].a, a.units[0].h), (5, 9));
        assert_eq!((a.units[1].a, a.units[1].h), (6, 11));
        a.effect_damage(&[0], 20, &mut rng);
        a.resolve_fallen(&mut rng);
        assert_eq!((a.units[0].a, a.units[0].h), (11, 20));
    }
    #[test]
    fn redemption_waits_for_death_and_consumes_once() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let board = [body("Host", 5, 9)];
        let mut a = Side::new(&board, &cat, (1, 1));
        a.secrets = traps(&["TB_Bacon_Secrets_10".into()]);
        a.attacked(0, &mut rng);
        assert_eq!(a.secrets.len(), 1);
        a.units[0].a += 8;
        a.units[0].h = 0;
        a.resolve_fallen(&mut rng);
        assert!(a.secrets.is_empty());
        assert_eq!((a.units[0].a, a.units[0].h), (5, 1));
        a.units[0].h = 0;
        a.resolve_fallen(&mut rng);
        assert!(a.units.is_empty());
    }
    #[test]
    fn beast_bonus_applied_once_before_slamma() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut board = [body("Sewer Lord", 57, 59), body("Banana Slamma", 49, 52)];
        for c in &mut board {
            c.combat.beast_aura = Some(46);
        }
        let mut a = Side::new(&board, &cat, (1, 1));
        a.units[0].h = 0;
        a.resolve_fallen(&mut rng);
        assert_eq!((a.units[0].a, a.units[0].h), (98, 48));
        assert_eq!((a.units[2].a, a.units[2].h), (49, 52));
    }
    #[test]
    fn wingmen_spend_once_and_preserve_regular_attacker() {
        let cat = Catalog::default();
        let mut w = crate::log::Wave::default();
        w.left.board = vec![
            body("Left", 1, 9),
            body("Middle", 1, 9),
            body("Right", 1, 9),
        ];
        for i in [0, 2] {
            w.left.board[i].combat.wingmen = true;
        }
        w.right.board = vec![body("Target", 1, 5)];
        let sim = example_fight(&w, &cat, 0).unwrap();
        let names = sim
            .events
            .iter()
            .filter(|e| e.kind == "Strike")
            .map(|e| e.detail.split_whitespace().next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(&names[..3], &["Left", "Right", "Left"]);
        assert_eq!(
            sim.events.iter().filter(|e| e.kind == "Immediate").count(),
            2
        );
    }
    #[test]
    fn replacement_left_of_next_attacker_does_not_jump_queue() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let board = [body("Sewer Rat", 3, 2), body("Next", 2, 2)];
        let mut a = Side::new(&board, &cat, (1, 1));
        a.cursor = 1;
        a.units[0].h = 0;
        a.resolve_fallen(&mut rng);
        assert_eq!(a.units[a.cursor].name, "Next");
    }
    #[test]
    fn reanimation_waits_for_room_and_preserves_exact_buffs() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut b = crate::log::Seen {
            board: vec![body("Other", 1, 1); 7],
            ..Default::default()
        };
        let mut c = body("Held", 39, 30);
        c.reborn = true;
        c.zone_position = 5;
        b.reanimation = Some(Box::new(c));
        let mut a = Side::from_seen(&b, &cat);
        a.builders(&mut rng);
        assert!(a.reanimation.is_some());
        a.units.remove(4);
        a.builders(&mut rng);
        assert_eq!(
            (
                a.units[4].name,
                a.units[4].a,
                a.units[4].h,
                a.units[4].reborn
            ),
            ("Held", 39, 30, true)
        );
        a.units.remove(4);
        a.builders(&mut rng);
        assert_eq!(a.units.len(), 6);
    }
    #[test]
    fn placement_requires_recent_scout_and_rechecks_full_move() {
        let cat = Catalog::default();
        let mut s = State {
            mode: "solo".into(),
            turn: 7,
            health: 30,
            ..Default::default()
        };
        let us = crate::log::Seen {
            board: vec![body("Small", 1, 1), body("Big", 10, 9)],
            ..Default::default()
        };
        let mut enemy = crate::log::Seen {
            tier: 3,
            turn: 6,
            board: vec![body("Threat", 10, 10)],
            ..Default::default()
        };
        let m = live_position(&s, &cat, &us, &enemy, None).unwrap();
        assert!(m.2.contains("win 0→100%") && m.2.contains("scout T6"));
        enemy.turn = 4;
        assert!(live_position(&s, &cat, &us, &enemy, None).is_none());
        enemy.turn = 6;
        s.alternate = true;
        assert!(live_position(&s, &cat, &us, &enemy, None).is_none());
    }
    #[test]
    fn shield_layers_delay_loss_triggers_and_do_not_spend_venom() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(16);
        let mut carrier = body("Carrier", 1, 2);
        carrier.divine_shield = true;
        let mut hammer = body("Hammer Hero", 1, 2);
        hammer.script_stats = Some((2, 3));
        let board = [carrier, body("Timewarped Bubblebot", 3, 8), hammer];
        let mut a = Side::new(&board, &cat, (1, 1));
        a.start(&mut rng);
        assert_eq!(a.units[0].tags.extra_shields, 2);
        let mut v = Unit {
            a: 12,
            venom: true,
            ..Default::default()
        };
        for i in 1..=3 {
            v.hit(&mut a.units[0]);
            a.after_hit(0, true, 2, &mut rng);
            assert_eq!(a.units[0].shield, i < 3);
            assert!(v.venom);
            assert_eq!(a.units[0].h, if i == 3 { 5 } else { 2 });
        }
        v.hit(&mut a.units[0]);
        assert!(!v.venom);
        assert_eq!(a.units[0].h, 0);
    }
    #[test]
    fn humming_bird_adds_attack_to_new_beasts_without_rebuffing_openers() {
        let mut rng = StdRng::seed_from_u64(17);
        let cat = Catalog::default();
        let mut bird = body("Humming Bird", 2, 3);
        bird.after_opening = true;
        let board = [bird, body("Banana Slamma", 3, 6)];
        let mut a = Side::new(&board, &cat, (1, 1));
        a.start(&mut rng);
        a.summon(
            &mut rng,
            &mut 2,
            Unit {
                a: 3,
                h: 2,
                beast: true,
                ..Default::default()
            },
            2,
        );
        assert_eq!(
            a.units.iter().map(|c| c.a).collect::<Vec<_>>(),
            [2, 3, 8, 8]
        );
    }
    #[test]
    fn reserve_fights_remaining_cublings_after_stalemate() {
        let cat = Catalog::default();
        let board = |name, a, h| crate::log::Seen {
            board: vec![body(name, a, h)],
            ..Default::default()
        };
        let mut actual = [
            board("Manasaber", 4, 1),
            board("Tusked Camper", 2, 3),
            board("Target", 1, 1),
            board("Manasaber", 4, 1),
        ];

        actual[0].board[0].divine_shield = true;
        assert_eq!(duos(actual.each_ref(), &cat, true), Some([100, 0, 0]));
    }
    #[test]
    fn warden_retargets_and_death_shots_resolve_before_victory() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(18);
        let mut w = body("Merciless Warden", 10, 10);
        w.golden = true;
        w.combat.avenge_progress = 3;
        let board = [w];
        let targets = [
            body("Small", 1, 3),
            body("Large", 1, 6),
            body("Largest", 2, 9),
        ];
        let mut a = Side::new(&board, &cat, (1, 1));
        let mut b = Side::new(&targets, &cat, (1, 1));
        a.casualty(1, Unit::default(), &mut rng);
        a.fire(&mut b, &mut rng);
        assert_eq!(b.units.len(), 1);
        assert_eq!(b.units[0].name, "Small");
        a.units.clear();
        a.casualty(
            0,
            Unit {
                name: "Baneling",
                a: 4,
                ..Default::default()
            },
            &mut rng,
        );
        fight(&mut a, &mut b, &mut rng);
        assert!(a.units.is_empty() && b.units.is_empty());
    }
    #[test]
    fn yshaarj_replays_only_first_two_aberrations_and_does_not_count_itself() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(11);
        let mut a = Side::new(&[], &cat, (1, 1));
        a.deity = Some(Deity {
            dbid: 132532,
            remaining: 4,
            attack: 99,
            health: 100,
        });
        for n in 1..=4 {
            a.casualty(
                0,
                Unit {
                    tribes: 1 << 10,
                    a: n,
                    last_health: n + 1,
                    ..Default::default()
                },
                &mut rng,
            );
        }
        assert_eq!(a.units[0].name, "Y'Shaarj");
        assert_eq!(a.units[0].a, 99);
        let d = a.units.remove(0);
        a.casualty(0, d, &mut rng);
        assert_eq!(
            a.units.iter().map(|u| (u.a, u.h)).collect::<Vec<_>>(),
            [(1, 2), (2, 3)]
        );
        assert_eq!(a.deity.unwrap().remaining, 0);
    }
    #[test]
    fn nzoth_rearms_and_cthun_conserves_distributed_stats() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(29);
        let mut a = Side::new(&[], &cat, (1, 1));
        a.deity = Some(Deity {
            dbid: 132510,
            remaining: 1,
            attack: 8,
            health: 9,
        });
        a.casualty(
            0,
            Unit {
                tribes: 1 << 10,
                ..Default::default()
            },
            &mut rng,
        );
        let d = a.units.remove(0);
        assert!(d.taunt);
        a.casualty(0, d, &mut rng);
        assert_eq!(a.deity.unwrap().remaining, 3);
        a.units = vec![
            Unit {
                a: 1,
                h: 1,
                ..Default::default()
            };
            3
        ];
        a.deity = Some(Deity {
            dbid: 130610,
            remaining: 1,
            attack: 11,
            health: 13,
        });
        a.casualty(
            1,
            Unit {
                tribes: 1 << 10,
                ..Default::default()
            },
            &mut rng,
        );
        assert_eq!(a.units.iter().map(|u| u.a).sum::<i32>(), 25);
        assert_eq!(a.units.iter().map(|u| u.h).sum::<i32>(), 29);
    }
    #[test]
    fn magnetic_assembler_and_builder_use_observed_counts_once() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(6);
        let mut builder = body("Prototype Builder", 2, 6);
        builder.automaton_count = Some(2);
        builder.combat.builder_ready = Some(true);
        builder.taunt = true;
        let board = [builder];
        let mut side = Side::new(&board, &cat, (1, 1));
        side.builders(&mut rng);
        side.builders(&mut rng);
        assert_eq!(side.units.len(), 2);
        assert!(side.units[1].taunt);
        assert_eq!(side.units[1].a, 11);
        side.casualty(
            0,
            Unit {
                tags: CombatTags {
                    assemblers: [1, 0],
                    ..Default::default()
                },
                ..Default::default()
            },
            &mut rng,
        );
        assert_eq!(side.units[0].a, 15);
        assert_eq!(side.units[2].a, 15);
    }
    #[test]
    fn warlord_applies_gems_before_refiner_improves_them() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(6);
        let board = [
            body("Sanguine Refiner", 11, 33),
            body("Bloodsnout Warlord", 5, 5),
        ];
        let other = [body("Target", 20, 18)];
        let mut a = Side::new(&board, &cat, (2, 7));
        let mut b = Side::new(&other, &cat, (1, 1));
        a.units[0].rally = true;
        a.attack(&mut b, &mut rng);
        assert_eq!((a.units[0].a, a.units[0].h), (17, 34));
        assert_eq!(a.g, (3, 8));
    }
    #[test]
    fn precise_trials_keep_rare_results_and_never_invent_ties() {
        let rare = trials(800, 10, 12, |_, i| (i != 799, i == 799, 15));
        assert_eq!(rare.samples, 800);
        assert_eq!(rare.odds, [99, 0, 1]);
        assert_eq!(rare.damage, 12. / 800.);
        assert_eq!(trials(800, 0, 0, |_, _| (true, true, 0)).odds, [0, 100, 0]);
    }
    #[test]
    fn unknown_deathrattle_withholds_projections_even_without_macaw() {
        let mut c = body("Unknown", 1, 1);
        c.deathrattle = true;
        assert_eq!(omitted(&[c], &[]), Some("Unknown"));
    }
    #[test]
    fn greenskeeper_fires_rightmost_death_and_jazzer_with_brann() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(61);
        let board = [
            "Timewarped Greenskeeper",
            "Prickly Piper",
            "Brann Bronzebeard",
            "Moon-Bacon Jazzer",
            "Foul Egg",
        ]
        .map(|name| body(name, 3, 5));
        let enemy = [body("Enemy", 1, 10)];
        let mut a = Side::new(&board, &cat, (1, 1));
        let mut b = Side::new(&enemy, &cat, (1, 1));
        a.attack(&mut b, &mut rng);
        assert_eq!(a.g, (1, 3));
        assert_eq!(a.units[5].name, "Undead Chicken");
    }
    #[test]
    fn mixed_boards_remain_bounded_and_deterministic() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(88);
        let pool = [
            "Cave Hydra",
            "Foul Egg",
            "Monstrous Macaw",
            "Jailbird Juggernaut",
            "Titus Rivendare",
            "Obsidian Ravager",
            "Baneling",
            "Sewer Lord",
            "Merciless Warden",
            "Drifting Sacrifice",
            "Leeroy the Reckless",
            "Timewarped Chimera",
            "Manasaber",
            "Deflect-o-Bot",
            "Cord Puller",
        ];
        for _ in 0..512 {
            let mut build = || {
                (0..rng.gen_range(1..=7))
                    .map(|_| {
                        let mut c = body(
                            pool[rng.gen_range(0..pool.len())],
                            rng.gen_range(0..30),
                            rng.gen_range(1..30),
                        );
                        c.divine_shield = rng.gen_bool(0.25);
                        c.golden = rng.gen_bool(0.25);
                        c.reborn = rng.gen_bool(0.25);
                        c.windfury = rng.gen_bool(0.25);
                        c.taunt = rng.gen_bool(0.25);
                        c.stealth = Some(rng.gen_bool(0.15));
                        c.venomous = rng.gen_bool(0.1);
                        c.tribes.push("ABERRATION".into());
                        c
                    })
                    .collect::<Vec<_>>()
            };
            let (a, b) = (build(), build());
            let mut l = Side::new(&a, &cat, (1, 1));
            let mut r = Side::new(&b, &cat, (1, 1));
            l.whelp = Some(3);
            r.deity = Some(Deity {
                dbid: 132532,
                remaining: 4,
                attack: 50,
                health: 60,
            });
            let (mut x, mut y, mut repeat) = (l.clone(), r.clone(), rng.clone());
            fight(&mut l, &mut r, &mut rng);
            fight(&mut x, &mut y, &mut repeat);
            for (first, second) in [(l, x), (r, y)] {
                assert!(first.units.len() <= 7 && first.units.iter().all(|u| u.h > 0));
                let signature = |s: &Side| {
                    s.units
                        .iter()
                        .map(|u| (u.a, u.h, u.shield))
                        .collect::<Vec<_>>()
                };
                assert_eq!(signature(&first), signature(&second));
            }
        }
    }
    #[test]
    fn invulnerability_blocks_retaliation_only() {
        let mut rng = StdRng::seed_from_u64(9);
        let cat = Catalog::default();
        let mut watcher = body("Wave Watcher", 5, 3);
        watcher.immune_while_attacking = Some(true);
        watcher.divine_shield = true;
        let mut snake = body("Enemy", 10, 20);
        snake.venomous = true;
        let left = [watcher];
        let right = [snake];
        let mut a = Side::new(&left, &cat, (1, 1));
        let mut b = Side::new(&right, &cat, (1, 1));
        assert!(!a.units[0].plain_copy().attack_immune);
        assert!(
            Unit::from(&body("Warpwing", 2, 2), &cat)
                .plain_copy()
                .attack_immune
        );
        for _ in 0..2 {
            a.exchange(0, &mut b, 0, &mut rng);
        }
        assert_eq!(b.units[0].h, 10);
        assert!(a.units[0].shield && b.units[0].venom);
        b.exchange(0, &mut a, 0, &mut rng);
        assert!(!a.units[0].shield);
        b.exchange(0, &mut a, 0, &mut rng);
        assert!(a.units.is_empty());
    }
    #[test]
    fn pack_waits_for_room_copies_before_damage_and_triggers_once() {
        let mut rng = StdRng::seed_from_u64(8);
        let cat = Catalog::default();
        let mut target = body("Target", 9, 11);
        target.divine_shield = true;
        let board = vec![target; 7];
        let mut side = Side::new(&board, &cat, (1, 1));
        side.secrets = vec![Trap::Pack];
        side.attacked(0, &mut rng);
        assert_eq!(side.secrets.len(), 1);
        side.units.pop();
        side.attacked(0, &mut rng);
        assert_eq!(side.units.len(), 7);
        let copy = side.units.pop().unwrap();
        assert_eq!((copy.a, copy.h, copy.name), (3, 3, "Target"));
        assert!(copy.shield);
        side.attacked(0, &mut rng);
        assert_eq!(side.units.len(), 6);
    }
    #[test]
    fn reserve_wins_when_the_second_duel_clears_both_boards() {
        let cat = Catalog::default();
        let side = |a, h| crate::log::Seen {
            board: vec![body("Unit", a, h)],
            ..Default::default()
        };
        let lead = side(2, 3);
        let mut reserve = side(1, 1);
        reserve.unopposed = true;
        let first = side(1, 1);
        let last = side(2, 2);
        assert_eq!(
            duos([&lead, &reserve, &first, &last], &cat, true),
            Some([100, 0, 0])
        );
        assert_eq!(
            duos([&first, &last, &lead, &reserve], &cat, true),
            Some([0, 0, 100])
        );
    }
    #[test]
    fn captured_fights_and_teams_include_only_supported_secrets() {
        let cat = Catalog::default();
        let mut w = crate::log::Wave::default();
        w.left.board.push(body("Defender", 0, 1));
        w.right.board.push(body("Attacker", 1, 1));
        assert_eq!(captured_odds(&w, &cat, 32), Some([0, 0, 100]));
        w.left.secrets.push("TB_Bacon_Secrets_15".into());
        assert_eq!(captured_odds(&w, &cat, 32), Some([100, 0, 0]));
        let ally = w.right.clone();
        assert_eq!(
            duos([&w.left, &ally, &w.right, &ally], &cat, true),
            Some([100, 0, 0])
        );
        w.right.secrets.push(String::new());
        assert!(captured_odds(&w, &cat, 32).is_none());
        assert!(duos([&w.left, &ally, &w.right, &ally], &cat, true).is_none());
    }
    #[test]
    fn sandy_needs_a_teammate_and_uses_highest_health() {
        let cat = Catalog::default();
        let sandy = crate::log::Seen {
            board: vec![body("Sandy", 1, 1)],
            ..Default::default()
        };
        let ally = crate::log::Seen {
            board: vec![body("small", 1, 3), body("large", 5, 9)],
            ..Default::default()
        };
        assert_eq!(wave_blockers(&sandy).next(), Some("Sandy"));
        assert!(team_blocker([&sandy, &ally, &ally, &ally], false).is_none());
        let mut us = Side::from_seen(&sandy, &cat);
        us.copy_partner(&Side::from_seen(&ally, &cat), &mut StdRng::seed_from_u64(7));
        assert_eq!(us.units[0].name, "large");
    }
    #[test]
    fn monkey_consumes_rally_without_triggering_goldrinn() {
        let cat = Catalog::default();
        let mut cards = [
            body("Monstrous Macaw", 3, 5),
            body("Flying Monkey", 4, 4),
            body("Goldrinn, the Great Wolf", 6, 6),
        ];
        cards[1].deathrattle = true;
        cards[2].deathrattle = true;
        let enemy = [body("dummy", 0, 100)];
        for (expected, first) in [(0, "Flying Monkey"), (6, "Goldrinn, the Great Wolf")] {
            assert_eq!(cards[1].name, first);
            assert!(omitted(&cards, &enemy).is_none());
            let mut us = Side::new(&cards, &cat, (1, 1));
            let mut them = Side::new(&enemy, &cat, (1, 1));
            us.attack(&mut them, &mut StdRng::seed_from_u64(1));
            assert_eq!(us.beasts, expected);
            cards.swap(1, 2);
        }
        cards[1].name = "Unknown effect".into();
        assert_eq!(omitted(&cards, &enemy), Some("Unknown effect"));
    }
    #[test]
    fn juggernaut_resolves_golem_before_normal_attack() {
        let cat = Catalog::default();
        for (size, hp, expected, remaining) in [(1, 3, 5, 0), (1, 10, 3, 4), (7, 10, 3, 7)] {
            let mut cards = vec![body("friend", 1, 1); size];
            cards[0] = body("Jailbird Juggernaut", 3, 5);
            let enemy = [body("dummy", 2, hp)];
            let mut us = Side::new(&cards, &cat, (1, 1));
            let mut them = Side::new(&enemy, &cat, (1, 1));
            us.attack(&mut them, &mut StdRng::seed_from_u64(1));
            assert_eq!(us.units.len(), (size + 1).min(7));
            assert_eq!(us.units[0].h, expected);
            assert_eq!(them.units.first().map_or(0, |u| u.h), remaining);
        }
    }
    #[test]
    fn resilient_applies_to_defender_only_and_rounds_up() {
        let mut a = Unit {
            a: 5,
            h: 10,
            resilient: true,
            ..Default::default()
        };
        let mut b = a;
        a.strike(&mut b);
        b.hit(&mut a);
        assert_eq!((a.h, b.h), (5, 7));
    }
    #[test]
    fn ghastcoiler_samples_printed_deathrattles_and_kangor_restores_base_stats() {
        let mut cat = Catalog::default();
        cat.cards.insert(
            "rat".into(),
            Def {
                card_id: "rat".into(),
                name: "Sewer Rat".into(),
                health: 2,
                attack: 3,
                mechanics: vec!["DEATHRATTLE".into()],
                is_pool_minion: true,
                ..Default::default()
            },
        );
        let cards = [body("Ghastcoiler", 1, 1)];
        let mut us = Side::new(&cards, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(2);
        let c = us.units.remove(0);
        us.casualty(0, c, &mut rng);
        assert_eq!(
            us.units.iter().map(|u| u.name).collect::<Vec<_>>(),
            ["Sewer Rat", "Sewer Rat"]
        );
        us.casualty(
            0,
            Unit {
                name: "Mech",
                mech: true,
                base: 2,
                base_health: 4,
                a: 99,
                h: 0,
                shield: true,
                ..Default::default()
            },
            &mut rng,
        );
        us.death(
            0,
            Unit {
                name: "Kangor's Apprentice",
                ..Default::default()
            },
            &mut rng,
        );
        assert_eq!(
            (us.units[0].a, us.units[0].h, us.units[0].shield),
            (2, 4, false)
        );
    }
    #[test]
    fn raynor_upgrades_apply_once_and_drop_on_plain_copies() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(3);
        let mut ship = Card {
            name: "Battlecruiser".into(),
            attack: 26,
            health: 15,
            deathrattle: true,
            ..Default::default()
        };
        assert!(unsupported(std::slice::from_ref(&ship)).next().is_some());
        ship.combat.cruiser = Some(Cruiser {
            twice: false,
            shot: 9,
            rally: 16,
            death: 15,
        });
        let body = Card {
            attack: 3,
            health: 8,
            ..Default::default()
        };
        let boards = [ship, body.clone()];
        assert!(unsupported(&boards).next().is_none());
        let enemy = [
            body,
            Card {
                attack: 20,
                health: 50,
                ..Default::default()
            },
        ];
        let mut them = Side::new(&enemy, &cat, (1, 1));
        let mut us = Side::new(&boards, &cat, (1, 1));
        us.bombs(&mut them, &mut rng);
        assert_eq!((them.units[0].h, them.units[1].h), (8, 41));
        let original = us.units[0];
        assert!(original.plain_copy().tags.cruiser.is_none());
        them.units.remove(0);
        us.attack(&mut them, &mut rng);
        assert_eq!((us.units[0].a, us.units[0].h), (34, 23));
        let mut boards = boards.clone();
        boards[0].after_opening = true;
        let mut captured = Side::new(&boards, &cat, (1, 1));
        captured.bombs(&mut them, &mut rng);
        assert_eq!(them.units[0].h, 15);
        boards[0].combat.cruiser.as_mut().unwrap().rally = -1;
        assert!(unsupported(&boards).next().is_some());
    }
    #[test]
    fn converter_uses_observed_scaling_for_each_death() {
        let cat = Catalog::default();
        let mut cards = [Card {
            name: "Timewarped Converter".into(),
            attack: 16,
            health: 14,
            deathrattle: true,
            reborn: true,
            golden: true,
            ..Default::default()
        }];
        assert!(unsupported(&cards).next().is_some());
        cards[0].script_stats = Some((66, 66));
        assert!(unsupported(&cards).next().is_none());
        let mut side = Side::new(&cards, &cat, (1, 1));
        side.deity = Some(Deity {
            dbid: 130610,
            remaining: 4,
            attack: 59,
            health: 35,
        });
        let mut rng = StdRng::seed_from_u64(1);
        for (a, h) in [(125, 101), (191, 167)] {
            let c = side.units.remove(0);
            side.death(0, c, &mut rng);
            let deity = side.deity.unwrap();
            assert_eq!((deity.attack, deity.health), (a, h));
        }
    }
    #[test]
    fn hand_stats_and_summons_are_distinct_from_playing() {
        let cat = Catalog::default();
        let mut s = State::default();
        for name in [
            "Sneed's New Shredder",
            "Choral Mrrrglr",
            "Costume Enthusiast",
        ] {
            s.board.push(Card {
                name: name.into(),
                attack: 1,
                health: 1,
                ..Default::default()
            });
        }
        for (reason, n) in [
            (HandRestriction::Locked, 20),
            (HandRestriction::DiesOnPlay, 5),
        ] {
            s.hand.push(Card {
                hand_restriction: Some(reason),
                card_type: "MINION".into(),
                attack: n,
                health: n,
                ..Default::default()
            });
        }
        s.sync_shredder();
        let mut side = Side::new(&s.board, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(7);
        side.start(&mut rng);
        assert_eq!((side.units[1].a, side.units[1].h), (26, 26));
        assert_eq!(side.units[2].a, 21);
        let body = side.units.remove(0);
        side.death(0, body, &mut rng);
        assert_eq!(side.units[0].h, 5);
        assert!(side.units[0].shield);
    }
    #[test]
    fn shredder_summons_shielded_highest_health_without_consuming_hand() {
        let cat = Catalog::default();
        let hand = vec![
            Card {
                name: "Manasaber".into(),
                card_type: "MINION".into(),
                attack: 4,
                health: 1,
                ..Default::default()
            },
            Card {
                name: "Tank".into(),
                card_type: "MINION".into(),
                attack: 2,
                health: 6,
                ..Default::default()
            },
        ];
        let mut cards = [Card {
            name: "Sneed's New Shredder".into(),
            attack: 2,
            health: 1,
            ..Default::default()
        }];
        assert!(unsupported(&cards).next().is_some());
        cards[0].shredder_hand = Some(hand);
        let mut rng = StdRng::seed_from_u64(7);
        for golden in [false, true] {
            cards[0].golden = golden;
            let mut side = Side::new(&cards, &cat, (1, 1));
            let body = side.units.remove(0);
            side.death(0, body, &mut rng);
            assert_eq!(side.units.len(), if golden { 2 } else { 1 });
            assert_eq!(side.units[0].name, "Tank");
            assert!(side.units.iter().all(|x| x.shield));
            assert_eq!(side.shredder.len(), 2);
            if golden {
                let saber = side.units.remove(1);
                side.death(1, saber, &mut rng);
                assert_eq!(side.units.iter().filter(|x| x.name == "Cubling").count(), 2);
            }
        }
    }
    #[test]
    fn wildfire_only_spills_excess_on_a_kill() {
        let cat = Catalog::default();
        for (name, golden, shield, expected) in [
            ("Wildfire Elemental", false, false, 17),
            ("Wildfire Elemental", true, false, 14),
            ("Wildfire Elemental", true, true, 20),
            ("Foe Reaper 4000", false, true, 8),
        ] {
            let units = ["left", "wall", "right"].map(|n| Card {
                name: n.into(),
                health: if n == "wall" { 3 } else { 10 },
                taunt: n == "wall",
                divine_shield: n == "wall" && shield,
                ..Default::default()
            });
            let cards = [Card {
                name: name.into(),
                golden,
                attack: 6,
                health: 2,
                ..Default::default()
            }];
            let mut us = Side::new(&cards, &cat, (1, 1));
            let mut them = Side::new(&units, &cat, (1, 1));
            us.attack(&mut them, &mut StdRng::seed_from_u64(4));
            assert_eq!(
                them.units
                    .iter()
                    .filter(|u| !u.taunt)
                    .map(|u| u.h)
                    .sum::<i32>(),
                expected
            );
        }
    }
    #[test]
    fn colossus_buffs_the_highest_health_for_each_overflow() {
        let cat = Catalog::default();
        let mut cards = vec![
            Card {
                attack: 1,
                health: 2,
                ..Default::default()
            };
            6
        ];
        cards[0].name = "Saronite Colossus".into();
        cards[0].golden = true;
        cards[1].health = 10;
        let mut side = Side::new(&cards, &cat, (1, 1));
        let mut pos = 6;
        side.summon(
            &mut StdRng::seed_from_u64(1),
            &mut pos,
            Unit {
                h: 1,
                ..Default::default()
            },
            3,
        );
        assert_eq!((side.units[1].a, side.units[1].h), (49, 58));
        assert_eq!(side.units[0].a, 1);
    }
    #[test]
    fn interior_slot_requires_confirmation_in_both_batches() {
        let cards = ["a", "b", "c", "d"].map(|name| Card {
            name: name.into(),
            ..Default::default()
        });
        for reject in [true, false] {
            let hint = search_order(&cards, &Catalog::default(), "test", true, |b, n| {
                if b[1].name == "d" && (!reject || n != 320) {
                    Some([70, 0, 30])
                } else {
                    Some([40, 0, 60])
                }
            });
            if reject {
                assert!(hint.is_none());
            } else {
                let (from, to, _) = hint.unwrap();
                assert_eq!((from, to), (3, 1));
            }
        }
    }
    #[test]
    fn cleave_removes_all_casualties_before_summons() {
        let cat = Catalog::default();
        let units = ["Sewer Rat", "target", "Harmless Bonehead"].map(|name| Card {
            name: name.into(),
            health: 1,
            attack: 8,
            taunt: name == "target",
            ..Default::default()
        });
        let cards = [Card {
            name: "Blade Collector".into(),
            attack: 2,
            health: 10,
            ..Default::default()
        }];
        let mut us = Side::new(&cards, &cat, (1, 1));
        let mut them = Side::new(&units, &cat, (1, 1));
        us.attack(&mut them, &mut StdRng::seed_from_u64(10));
        assert_eq!(us.units[0].h, 2);
        assert_eq!(
            them.units.iter().map(|u| u.name).collect::<Vec<_>>(),
            ["Half-Shell", "Skeleton", "Skeleton"]
        );
    }
    #[test]
    fn defense_mechanism_shields_two_other_minions_before_cleave() {
        let cat = Catalog::default();
        let units = ["left", "Defense Mechanism", "right"].map(|name| Card {
            name: name.into(),
            health: 1,
            attack: 1,
            golden: true,
            taunt: name == "Defense Mechanism",
            ..Default::default()
        });
        let cards = [Card {
            name: "Blade Collector".into(),
            attack: 2,
            health: 10,
            ..Default::default()
        }];
        let mut us = Side::new(&cards, &cat, (1, 1));
        let mut them = Side::new(&units, &cat, (1, 1));
        us.attack(&mut them, &mut StdRng::seed_from_u64(10));
        assert_eq!(them.units.len(), 2);
        assert!(them.units.iter().all(|v| !v.shield && v.h == 1));
    }
    #[test]
    fn deflect_triggers_on_successful_mech_summons_only() {
        let cat = Catalog::default();
        let cards = [Card {
            name: "Deflect-o-Bot".into(),
            attack: 2,
            health: 1,
            golden: true,
            ..Default::default()
        }];
        let mut us = Side::new(&cards, &cat, (1, 1));
        let mut i = 1;
        us.summon(
            &mut StdRng::seed_from_u64(2),
            &mut i,
            Unit {
                h: 1,
                ..Default::default()
            },
            5,
        );
        assert!(!us.units[0].shield);
        us.death(
            6,
            Unit {
                name: "Cord Puller",
                ..Default::default()
            },
            &mut StdRng::seed_from_u64(5),
        );
        us.summon(
            &mut StdRng::seed_from_u64(2),
            &mut i,
            Unit {
                h: 1,
                mech: true,
                ..Default::default()
            },
            1,
        );
        assert_eq!((us.units[0].a, us.units[0].shield), (6, true));
    }
    #[test]
    fn crasher_counts_only_excess_summons_and_buffs_the_new_unit() {
        let cat = Catalog::default();
        let mut cards = vec![
            Card {
                attack: 1,
                health: 1,
                ..Default::default()
            };
            6
        ];
        cards[0].name = "Catacomb Crasher".into();
        cards[0].golden = true;
        let mut side = Side::new(&cards, &cat, (1, 1));
        let mut pos = 6;
        side.summon(
            &mut StdRng::seed_from_u64(2),
            &mut pos,
            Unit {
                a: 1,
                h: 1,
                ..Default::default()
            },
            3,
        );
        assert_eq!(side.units.len(), 7);
        assert!(side.units.iter().all(|v| (v.a, v.h) == (13, 9)));
    }
    #[test]
    fn hammer_uses_observed_values_on_both_sides_after_simultaneous_hits() {
        let cat = Catalog::default();
        let cards = [Card {
            name: "Hammer Hero".into(),
            golden: true,
            script_stats: Some((6, 6)),
            health: 1,
            attack: 2,
            divine_shield: true,
            ..Default::default()
        }];
        let mut us = Side::new(&cards, &cat, (1, 1));
        let mut them = us.clone();
        us.attack(&mut them, &mut StdRng::seed_from_u64(1));
        for side in [us, them] {
            assert_eq!((side.units[0].a, side.units[0].h), (8, 7));
            assert!(!side.units[0].shield);
        }
    }
    #[test]
    fn piper_requires_damage_and_caps_at_three() {
        let cat = Catalog::default();
        let cards = [Card {
            name: "Timewarped Piper".into(),
            golden: true,
            health: 10,
            attack: 1,
            divine_shield: true,
            ..Default::default()
        }];
        let mut us = Side::new(&cards, &cat, (1, 1));
        let mut them = us.clone();
        let mut rng = StdRng::seed_from_u64(1);
        us.attack(&mut them, &mut rng);
        assert_eq!(us.g, (1, 1));
        for _ in 0..5 {
            us.attack(&mut them, &mut rng);
        }
        assert_eq!(us.g, (7, 1));
        assert_eq!(them.g, (7, 1));
    }
    #[test]
    fn roogug_copies_each_gem_to_another_minion() {
        let cat = Catalog::default();
        let cards = ["Geomagus Roogug", "friend"].map(|name| Card {
            name: name.into(),
            golden: true,
            health: 1,
            ..Default::default()
        });
        let mut side = Side::new(&cards, &cat, (2, 3));
        side.play_gems(0, 2, &mut StdRng::seed_from_u64(42));
        assert_eq!((side.units[0].a, side.units[0].h), (4, 7));
        assert_eq!((side.units[1].a, side.units[1].h), (8, 13));
        let pair = [cards[0].clone(), cards[0].clone()];
        assert!(omitted(&pair, &[]).is_none());
        let mut copies = Side::new(&pair, &cat, (1, 1));
        copies.play_gems(0, 1, &mut StdRng::seed_from_u64(1));
        assert_eq!((copies.units[0].a, copies.units[1].a), (5, 2));
    }
    #[test]
    fn jazzer_stacks_with_titus_and_buff_applies_to_future_gems() {
        let cat = Catalog::default();
        let cards = [Card {
            name: "Titus Rivendare".into(),
            health: 1,
            ..Default::default()
        }];
        let mut side = Side::new(&cards, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(7);
        side.death(
            0,
            Unit {
                name: "Timewarped Jazzer",
                gold: true,
                ..Default::default()
            },
            &mut rng,
        );
        assert_eq!(side.g, (1, 13));
        assert_eq!(side.units[0].h, 1);
        side.play_gems(0, 1, &mut rng);
        assert_eq!(side.units[0].h, 14);
    }
    #[test]
    fn ritual_overflow_matches_recorded_macaw_opening() {
        let cards = [
            "Monstrous Macaw",
            "Wintergrasp Ghoul",
            "Balinda Stonehearth",
            "Scaretaker",
            "Thundering Abomination",
            "Catacomb Crasher",
            "Titus Rivendare",
        ]
        .map(|name| Card {
            name: name.into(),
            golden: matches!(
                name,
                "Monstrous Macaw" | "Thundering Abomination" | "Catacomb Crasher"
            ),
            rituals: (name == "Wintergrasp Ghoul").then_some(12),
            undead_bonus: (name == "Wintergrasp Ghoul").then_some(133),
            attack: 147,
            health: 97,
            ..Default::default()
        });
        let cat = Catalog::default();
        let mut side = Side::new(&cards, &cat, (1, 1));
        let dummy = [Card {
            health: 999,
            attack: 0,
            ..Default::default()
        }];
        let mut enemy = Side::new(&dummy, &cat, (1, 1));
        side.attack(&mut enemy, &mut StdRng::seed_from_u64(8));
        assert_eq!(side.units.len(), 7);
        assert_eq!((side.units[0].a, side.units[0].h), (435, 289));
        assert_eq!(side.units[4].a, 435 + 48 * 18);
        assert_eq!(enemy.units[0].h, 999 - 435);
    }
    #[test]
    fn ritual_uses_army_bonus_on_new_summons_and_is_lost_on_reborn() {
        let c = [Card {
            name: "Wintergrasp Ghoul".into(),
            attack: 137,
            health: 4,
            rituals: Some(2),
            undead_bonus: Some(133),
            reborn: true,
            ..Default::default()
        }];
        let cat = Catalog::default();
        let mut s = Side::new(&c, &cat, (1, 1));
        let ghoul = s.units.remove(0);
        assert_eq!(ghoul.a, 137);
        s.death(0, ghoul, &mut StdRng::seed_from_u64(9));
        assert_eq!(s.units.len(), 3);
        assert_eq!((s.units[0].a, s.units[1].a), (134, 134));
        assert_eq!(s.units[2].rituals, 0);
    }
    #[test]
    fn rylak_uses_both_adjacent_jazzers_for_rally_and_death() {
        let mut cards = [
            "Monstrous Macaw",
            "Moon-Bacon Jazzer",
            "Timewarped Rylak",
            "Moon-Bacon Jazzer",
            "Titus Rivendare",
        ]
        .map(|name| Card {
            name: name.into(),
            attack: 1,
            health: 3,
            deathrattle: name == "Timewarped Rylak",
            ..Default::default()
        });
        cards[1].golden = true;
        cards[2].golden = true;
        assert!(unsupported(&cards).next().is_none());
        let cat = Catalog::default();
        let mut side = Side::new(&cards, &cat, (1, 1));
        let mut enemy = Side::new(&cards[..1], &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(3);
        side.attack(&mut enemy, &mut rng);
        assert_eq!(side.g, (1, 13));
        let r = side.units.remove(2);
        side.death(2, r, &mut rng);
        assert_eq!(side.g, (1, 25));
        cards[1].name = "Unknown Battlecry".into();
        assert_eq!(unsupported(&cards).next(), Some("Timewarped Rylak"));
    }
    #[test]
    fn gatherer_fires_once_when_cublings_fill_board() {
        let mut cards = vec![
            Card {
                attack: 2,
                health: 3,
                ..Default::default()
            };
            4
        ];
        cards[0].name = "Patron Gatherer".into();
        cards[0].script_stats = Some((1, 2));
        let cat = Catalog::default();
        let mut s = Side::new(&cards, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(7);
        s.death(
            2,
            Unit {
                name: "Manasaber",
                gold: true,
                ..Default::default()
            },
            &mut rng,
        );
        assert_eq!(s.units.len(), 7);
        assert_eq!((s.units[0].a, s.units[0].h), (4, 4));
        assert_eq!((s.units[2].a, s.units[2].h), (2, 2));
        s.units.pop();
        s.summon(&mut rng, &mut 6, Unit::default(), 1);
        assert_eq!(s.units[0].a, 4);
    }
    #[test]
    fn abomination_tracks_undead_summons_and_overflow() {
        let cards = vec![
            Card {
                health: 1,
                attack: 1,
                ..Default::default()
            };
            6
        ];
        let cat = Catalog::default();
        let mut side = Side::new(&cards, &cat, (1, 1));
        side.units[0].name = "Thundering Abomination";
        side.units[0].gold = true;
        let mut rng = StdRng::seed_from_u64(9);
        let mut slot = 6;
        side.summon(
            &mut rng,
            &mut slot,
            Unit {
                undead: true,
                h: 1,
                ..Default::default()
            },
            2,
        );
        assert_eq!((side.units[0].a, side.units[0].h), (25, 25));
        side.summon(&mut rng, &mut slot, Unit::default(), 1);
        assert_eq!(side.units[0].a, 25);
    }
    #[test]
    fn whelp_attacks_on_fourth_death_preserves_order_and_grows() {
        let cat = Catalog::default();
        let cards = [Card {
            attack: 1,
            health: 20,
            ..Default::default()
        }];
        let mut side = Side::new(&cards, &cat, (1, 1));
        let mut other = Side::new(&cards, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(2);
        side.whelp = Some(3);
        side.death(0, Unit::default(), &mut rng);
        for _ in 0..3 {
            side.casualty(0, Unit::default(), &mut rng);
        }
        assert!(side.immediate_attacks.is_empty());
        side.casualty(0, Unit::default(), &mut rng);
        assert!(!side.immediate_attacks.is_empty());
        assert_eq!(side.units[1].h, 3);
        side.immediate(&mut other, &mut rng);
        assert_eq!(other.units[0].h, 17);
        assert_eq!(side.cursor, 0);
        assert!(side.immediate_attacks.is_empty());
        for _ in 0..4 {
            side.casualty(0, Unit::default(), &mut rng);
        }
        assert_eq!(side.units[2].a, 4);
        assert_eq!(side.whelp, Some(5));
    }
    #[test]
    fn whelp_can_rescue_a_defeated_board_but_never_exceeds_seven() {
        let cards = vec![
            Card {
                health: 1,
                attack: 1,
                ..Default::default()
            };
            7
        ];
        let cat = Catalog::default();
        let mut a = Side::new(&cards, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(3);
        a.whelp = Some(4);
        a.deaths = 3;
        a.casualty(0, Unit::default(), &mut rng);
        assert_eq!(a.units.len(), 7);
        assert!(a.immediate_attacks.is_empty());
        a.units.clear();
        a.deaths = 7;
        a.casualty(0, Unit::default(), &mut rng);
        assert_eq!(a.units.len(), 1);
        assert!(!a.immediate_attacks.is_empty());
    }
    #[test]
    fn known_power_keeps_overflow_guard() {
        let mut s = crate::log::Seen {
            hero: "Sylvar Onyxia".into(),
            whelp: Some(32),
            ..Default::default()
        };
        assert!(wave_blockers(&s).next().is_none());
        s.board.push(Card {
            name: "Catacomb Crasher".into(),
            ..Default::default()
        });
        assert!(wave_blockers(&s).next().unwrap().contains("overflow"));
    }
    #[test]
    fn unknown_whelp_stats_block_team_odds() {
        let board = crate::log::Seen {
            hero: "Sylvar Onyxia".into(),
            board: vec![Card {
                attack: 1,
                health: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(duos([&board; 4], &Catalog::default(), true).is_none());
    }
    #[test]
    fn macaw_does_not_skip_a_hand_only_deathrattle() {
        let cards = ["Monstrous Macaw", "Wintergrasp Ghoul", "Prickly Piper"].map(|name| Card {
            name: name.into(),
            health: 4,
            attack: 1,
            deathrattle: name != "Monstrous Macaw",
            ..Default::default()
        });
        assert!(unsupported(&cards).next().is_none());
        let cat = Catalog::default();
        let mut side = Side::new(&cards, &cat, (1, 1));
        let mut enemy = Side::new(&cards[..1], &cat, (1, 1));
        side.attack(&mut enemy, &mut StdRng::seed_from_u64(7));
        assert_eq!(side.g, (1, 1));
    }
    #[test]
    fn jaws_of_death_triggers_once_before_the_first_attack() {
        let cat = Catalog::default();
        let mut source = body("Land Upheaver", 8, 7);
        source.tribes = vec!["ELEMENTAL".into()];
        source.script_stats = Some((21, 14));
        source.reborn = true;
        source.combat.jaws_of_death = true;
        let mut cards = [source];
        for opened in [true, false] {
            cards[0].after_opening = opened;
            let mut s = Side::new(&cards, &cat, (1, 1));
            s.start(&mut StdRng::seed_from_u64(5));
            assert_eq!(s.units.len(), 1);
            assert!(s.units[0].reborn);
            assert_eq!(s.units[0].a, if opened { 8 } else { 29 });
        }
    }
    #[test]
    fn windfury_stops_when_an_intervening_deathrattle_kills_the_attacker() {
        let cat = Catalog::default();
        let mut striker = body("Attacker", 5, 5);
        striker.windfury = true;
        let mut bomb = body("Baneling", 3, 1);
        bomb.taunt = true;
        let left = [striker];
        let right = [bomb, body("Other", 1, 9)];
        let mut a = Side::new(&left, &cat, (1, 1));
        let mut b = Side::new(&right, &cat, (1, 1));
        a.attack(&mut b, &mut StdRng::seed_from_u64(1));
        assert!(a.units.is_empty());
        assert_eq!(b.units[0].h, 9);
    }
    #[test]
    fn magnetic_menace_summons_mechs_before_reborn_and_does_not_transfer() {
        let cat = Catalog::default();
        let mut host = body("Host", 3, 2);
        host.combat.menace = [0, 1];
        host.reborn = true;
        host.deathrattle = true;
        let board = [host, body("Deflect-o-Bot", 3, 2)];
        assert!(unsupported(&board).next().is_none());
        let mut a = Side::new(&board, &cat, (1, 1));
        let victim = a.units.remove(0);
        a.death(0, victim, &mut StdRng::seed_from_u64(3));
        assert_eq!(a.units.len(), 5);
        assert!(a.units[..3].iter().all(|u| u.mech && u.a == 2 && u.h == 2));
        assert_eq!(a.units[3].tags.menace, [0, 0]);
        assert_eq!(a.units[4].a, 9);
    }
    #[test]
    fn rally_damage_precedes_contact_and_never_hits_the_reborn_replacement() {
        let cat = Catalog::default();
        let board = [body("Monstrous Macaw", 5, 2), body("Baneling", 9, 1)];
        let mut defender = body("Body", 10, 3);
        defender.reborn = true;
        let targets = [defender];
        let mut us = Side::new(&board, &cat, (1, 1));
        let mut them = Side::new(&targets, &cat, (1, 1));
        let original = them.units[0].serial;
        us.attack(&mut them, &mut StdRng::seed_from_u64(10));
        assert_eq!(us.units[0].h, 2);
        assert_eq!(them.units.len(), 1);
        assert_ne!(them.units[0].serial, original);
        assert_eq!(them.units[0].h, 1);
        assert_eq!(us.cursor, 1);
    }
    #[test]
    fn warden_killing_leeroy_destroys_the_source_even_if_its_slot_changes() {
        let cat = Catalog::default();
        let mut w = body("Merciless Warden", 4, 7);
        w.combat.avenge_progress = 3;
        let board = [w];
        let rival = [body("Leeroy the Reckless", 6, 2)];
        let mut a = Side::new(&board, &cat, (1, 1));
        let mut b = Side::new(&rival, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(9);
        a.casualty(
            0,
            Unit {
                name: "Manasaber",
                ..Default::default()
            },
            &mut rng,
        );
        a.settle(&mut b, &mut rng);
        assert!(b.units.is_empty());
        assert_eq!(
            a.units.iter().map(|u| u.name).collect::<Vec<_>>(),
            ["Cubling", "Cubling"]
        );
    }
    #[test]
    fn simultaneous_mech_deaths_are_available_to_kangor() {
        let mut mech = body("Mech", 4, 2);
        mech.tribes = vec!["MECHANICAL".into()];
        let board = [body("Kangor's Apprentice", 1, 1), mech];
        let cat = Catalog::default();
        let mut a = Side::new(&board, &cat, (1, 1));
        let mut rng = StdRng::seed_from_u64(5);
        a.effect_damage(&[0, 1], 10, &mut rng);
        a.resolve_fallen(&mut rng);
        assert_eq!(a.units.len(), 1);
        assert_eq!(a.units[0].name, "Mech");
    }
    #[test]
    fn recorded_example_uses_the_same_rng_and_rules_as_forecast() {
        let cat = Catalog::default();
        let mut wave = crate::log::Wave::default();
        wave.left.board = vec![body("Monstrous Macaw", 4, 2), body("Baneling", 8, 3)];
        wave.right.board = vec![body("Small", 3, 3), body("Large", 8, 9)];
        let mut counts = [0; 3];
        for i in 0..320 {
            let trial = example_fight(&wave, &cat, i).unwrap();
            assert!(!trial.events.is_empty());
            counts[match trial.outcome {
                "Win" => 0,
                "Loss" => 2,
                _ => 1,
            }] += 1;
        }
        let odds = captured_odds(&wave, &cat, 320).unwrap();
        for i in 0..3 {
            assert!((odds[i] * 320 - counts[i] * 100).abs() <= 320);
        }
        assert!(example_fight(&wave, &cat, 320).is_none());
        wave.left.board[0].name = "Unknown".into();
        wave.left.board[0].deathrattle = true;
        assert!(example_fight(&wave, &cat, 0).is_none());
    }
    #[test]
    fn macaw_triggers_leftmost_without_consuming_reborn() {
        let cards = ["Sewer Rat", "Monstrous Macaw", "Manasaber"].map(|name| Card {
            name: name.into(),
            health: 3,
            attack: 1,
            reborn: true,
            ..Default::default()
        });
        let cat = Catalog::default();
        let mut team = Side::new(&cards, &cat, (1, 1));
        team.cursor = 1;
        let mut other = Side::new(&cards[..1], &cat, (1, 1));
        team.attack(&mut other, &mut StdRng::seed_from_u64(4));
        assert_eq!(
            team.units.iter().map(|u| u.name).collect::<Vec<_>>(),
            ["Sewer Rat", "Half-Shell", "Monstrous Macaw", "Manasaber"]
        );
        assert!(team.units[0].reborn);
        assert_eq!(team.units[2].h, 2);
        assert_eq!(team.units[team.cursor].name, "Manasaber");
    }
    fn sided<'a>(cards: &'a [Card], cat: &'a Catalog, power: Option<FightPower>) -> Side<'a> {
        let mut side = Side::new(cards, cat, (1, 1));
        side.power = power;
        side
    }
    #[test]
    fn a_hero_copy_waits_for_space_and_is_made_once() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut cards = vec![body("Small", 1, 1); 7];
        cards[1] = body("Strong", 9, 4);
        cards[1].divine_shield = true;
        cards[4] = body("Sturdy", 2, 30);
        for (power, name, at) in [
            (FightPower::CopyAttack, "Strong", 2),
            (FightPower::CopyHealth, "Sturdy", 5),
        ] {
            let mut a = sided(&cards, &cat, Some(power));
            a.builders(&mut rng);
            assert_eq!((a.units.len(), a.power), (7, Some(power)));
            a.units.pop();
            a.builders(&mut rng);
            assert_eq!(a.units.len(), 7);
            let copy = a.units[at];
            let original = a.units[at - 1];
            assert_eq!((copy.name, copy.a, copy.h), (name, original.a, original.h));
            assert_eq!(copy.shield, original.shield);
            a.units.pop();
            a.builders(&mut rng);
            assert_eq!((a.units.len(), a.power), (6, None));
        }
    }
    #[test]
    fn a_tentacle_joins_on_the_right_with_taunt() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let cards = vec![body("Small", 1, 1); 6];
        let mut a = sided(&cards, &cat, Some(FightPower::Tentacle(24)));
        a.builders(&mut rng);
        let t = a.units[6];
        assert_eq!(
            (t.name, t.a, t.h, t.taunt),
            ("Ozumat's Tentacle", 24, 24, true)
        );
        assert_eq!(a.power, None);
        for (power, blocked) in [
            (FightPower::Tentacle(24), false),
            (FightPower::Tentacle(0), true),
            (FightPower::Shot, true),
            (FightPower::CopyAttack, false),
        ] {
            let s = crate::log::Seen {
                power: Some(power),
                ..Default::default()
            };
            assert_eq!(wave_blockers(&s).next().is_some(), blocked);
        }
    }
    #[test]
    fn greybough_blesses_only_summoned_minions() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut rat = body("Manasaber", 4, 1);
        rat.deathrattle = true;
        let cards = [body("Own", 3, 3), rat];
        let mut plain = sided(&cards, &cat, None);
        let mut a = sided(&cards, &cat, Some(FightPower::Sprout));
        assert_eq!(
            (a.units[0].a, a.units[0].h, a.units[0].taunt),
            (3, 3, false)
        );
        for side in [&mut plain, &mut a] {
            let c = side.units.remove(1);
            side.casualty(1, c, &mut rng);
        }
        assert_eq!(a.units.len(), plain.units.len());
        for (x, y) in a.units.iter().zip(&plain.units).skip(1) {
            assert_eq!((x.a, x.h, x.taunt), (y.a + 1, y.h + 2, true));
        }
    }
    #[test]
    fn rokara_rewards_the_killer_on_attack_defense_and_cleave() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mine = [body("Fighter", 5, 50)];
        let weak = [body("Weak", 1, 2), body("Weak", 1, 2), body("Weak", 1, 2)];
        let mut a = sided(&mine, &cat, Some(FightPower::Glory));
        let mut b = sided(&weak, &cat, None);
        a.exchange(0, &mut b, 0, &mut rng);
        assert_eq!((a.units[0].a, a.units[0].kept), (6, (1, 0)));
        b.exchange(0, &mut a, 0, &mut rng);
        assert_eq!((a.units[0].a, a.units[0].kept), (7, (2, 0)));
        let cleaver = [body("Blade Collector", 5, 50)];
        assert!(cleaves("Blade Collector"));
        let mut a = sided(&cleaver, &cat, Some(FightPower::Glory));
        let mut b = sided(&weak, &cat, None);
        a.exchange(0, &mut b, 1, &mut rng);
        assert_eq!(a.units[0].a, 8);
    }
    #[test]
    fn a_fish_repeats_the_deathrattles_it_saw() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut saber = body("Manasaber", 4, 1);
        saber.deathrattle = true;
        let mut fish = body(FISH, 2, 2);
        for gold in [false, true] {
            fish.golden = gold;
            let cards = [saber.clone(), fish.clone()];
            let mut a = sided(&cards, &cat, None);
            let c = a.units.remove(0);
            a.casualty(0, c, &mut rng);
            let brought = a.units.len() - 1;
            assert!(brought > 0);
            let at = a.units.iter().position(|u| u.name == FISH).unwrap();
            a.units.drain(..at);
            let c = a.units.remove(0);
            a.casualty(0, c, &mut rng);
            assert_eq!(a.units.len(), brought * (1 + usize::from(gold)));
            assert!(a.learned.is_empty());
        }
    }
    #[test]
    fn earth_summons_one_elemental_per_copy() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut c = body("Host", 5, 1);
        c.deathrattle = true;
        assert!(unknown_death(&c));
        c.combat.earth = 2;
        assert!(!unknown_death(&c));
        let cards = [c];
        let mut a = sided(&cards, &cat, None);
        let c = a.units.remove(0);
        a.casualty(0, c, &mut rng);
        assert_eq!(a.units.len(), 2);
        assert!(
            a.units
                .iter()
                .all(|u| (u.a, u.h, u.elemental) == (1, 1, true))
        );
    }
    #[test]
    fn a_rebuilt_ship_returns_whole_once() {
        let cat = Catalog::default();
        let mut rng = StdRng::seed_from_u64(1);
        let mut ship = body("Battlecruiser", 40, 60);
        ship.reborn = true;
        ship.combat.rebuilt = true;
        let mine = [ship];
        let foe = [body("Threat", 70, 100)];
        let mut a = sided(&mine, &cat, None);
        let mut b = sided(&foe, &cat, None);
        a.exchange(0, &mut b, 0, &mut rng);
        assert_eq!(
            (a.units[0].a, a.units[0].h, a.units[0].reborn),
            (40, 60, false)
        );
        a.exchange(0, &mut b, 0, &mut rng);
        assert!(a.units.is_empty());
    }
    #[test]
    fn both_halves_of_a_combined_minion_act() {
        let mut cat = Catalog::default();
        let mut c = body("Foul Egg", 3, 3);
        c.deathrattle = true;
        cat.by_db.insert(99200, "gargoyle".into());
        cat.by_db.insert(99116, "egg".into());
        for (id, name) in [("gargoyle", "Gilded Gargoyle"), ("egg", "Foul Egg")] {
            cat.cards.insert(
                id.into(),
                Def {
                    name: name.into(),
                    ..Default::default()
                },
            );
        }
        let mut rng = StdRng::seed_from_u64(1);
        c.name = "Risen Rider".into();
        c.combat.half = Some(99116);
        assert!(unsupported(std::slice::from_ref(&c)).next().is_none());
        let cards = [c.clone()];
        let mut a = sided(&cards, &cat, None);
        let u = a.units.remove(0);
        assert!(has_death(&u));
        a.casualty(0, u, &mut rng);
        assert_eq!((a.units.len(), a.units[0].a), (1, 3));
        for part in [0, 99167] {
            c.combat.half = Some(part);
            assert!(unsupported(std::slice::from_ref(&c)).next().is_some());
        }
    }
}
