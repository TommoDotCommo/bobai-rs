//! Deterministic Solo and Duos trials, including summons, Reborn and Rally.
use crate::model::*;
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
    printed: u8,
    dragon: bool,
    tier: i32,
    script: Option<(i32, i32)>,
    opened: bool,
    piper_hits: u8,
    rituals: u16,
    rush: bool,
}
impl<'a> Unit<'a> {
    fn from(c: &'a Card, cat: &Catalog) -> Self {
        let def = cat.cards.get(&c.card_id);
        let mut u = Self {
            name: &c.name,
            script: c.script_stats,
            opened: c.after_opening,
            piper_hits: 0,
            rituals: c.rituals.unwrap_or_default().min(100),
            rush: false,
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
            printed: 0,
            dragon: c.is("DRAGON"),
            tier: c.tier.max(1),
        };
        for (i, m) in [
            "TAUNT",
            "DIVINE_SHIELD",
            "WINDFURY",
            "VENOMOUS",
            "POISONOUS",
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
    fn mult(self) -> i32 {
        if self.gold { 2 } else { 1 }
    }
    fn hit(&mut self, target: &mut Self) {
        if self.a <= 0 {
            return;
        }
        if target.shield {
            target.shield = false
        } else if self.poison || self.venom {
            target.h = 0;
            self.venom = false
        } else {
            target.h -= self.a
        }
    }
    fn gem(&mut self, g: Gems, n: i32) {
        self.a += g.0 * n;
        self.h += g.1 * n
    }
}
#[derive(Clone)]
struct Side<'a> {
    units: Vec<Unit<'a>>,
    shredder: Vec<Unit<'a>>,
    g: Gems,
    automata: i32,
    cursor: usize,
    aura: i32,
    beasts: i32,
    undead: i32,
    whelp: Option<i32>,
    deaths: u32,
    pending: bool,
}
impl<'a> Side<'a> {
    fn new(board: &'a [Card], cat: &Catalog, g: Gems) -> Self {
        Self {
            shredder: board
                .iter()
                .find_map(|c| c.shredder_hand.as_ref())
                .into_iter()
                .flatten()
                .filter(|v| v.health > 0 && v.minion())
                .map(|v| Unit::from(v, cat))
                .collect(),
            units: board
                .iter()
                .filter(|c| c.health > 0)
                .map(|c| Unit::from(c, cat))
                .collect(),
            g,
            automata: board
                .iter()
                .filter_map(|c| c.automaton_count)
                .max()
                .unwrap_or(0),
            cursor: 0,
            aura: 0,
            beasts: 0,
            // Opening bodies already include the aura. Only new summons need it.
            undead: board
                .iter()
                .filter_map(|c| c.undead_bonus)
                .max()
                .unwrap_or(0),
            whelp: None,
            deaths: 0,
            pending: false,
        }
    }
    fn from_seen(s: &'a crate::log::Seen, cat: &Catalog) -> Self {
        let mut side = Self::new(&s.board, cat, s.gems);
        side.whelp = s.whelp;
        side
    }
    fn casualty(&mut self, i: usize, c: Unit<'a>, rng: &mut StdRng) {
        self.death(i, c, rng);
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
                rush: true,
                a: size,
                h: size,
                base: size,
                dragon: true,
                tier: 1,
                ..Default::default()
            },
            1,
        );
        self.pending |= fits;
    }
    // Whelps are inserted on the right. Their immediate attack must not
    // spend the next regular minion's turn.
    fn immediate(&mut self, other: &mut Self, rng: &mut StdRng) {
        if !std::mem::take(&mut self.pending) || self.units.is_empty() || other.units.is_empty() {
            return;
        }
        let next = self.cursor;
        let Some(i) = self.units.iter().position(|u| u.rush) else {
            return;
        };
        self.units[i].rush = false;
        self.cursor = i;
        self.attack(other, rng);
        self.cursor = next;
        self.pending = self.units.iter().any(|u| u.rush);
    }
    fn start(&mut self, rng: &mut StdRng) {
        // Only the local recruit board is pre-combat. Scouted snapshots already include triggers.
        for i in 0..self.units.len() {
            let source = self.units[i];
            let m = source.mult();
            if source.opened {
                continue;
            }
            match source.name {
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
                _ => {}
            }
        }
    }
    fn stars(&self) -> i32 {
        self.units.iter().map(|u| u.tier.max(1)).sum()
    }
    fn summon(&mut self, rng: &mut StdRng, i: &mut usize, mut c: Unit<'a>, n: i32) {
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
                }
            }
            if self.units.len() >= 7 {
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
                    }
                }
                continue;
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
            if *i < self.cursor {
                self.cursor += 1
            }
            self.units.insert(*i, c);
            if self.units.len() == 7 {
                // The first script tag falls from 1 to 0 on mission completion.
                let mut bonus = 0;
                for u in &mut self.units {
                    if u.name == "Patron Gatherer"
                        && u.script.is_some_and(|(remaining, _)| remaining == 1)
                    {
                        u.script = None;
                        bonus += u.mult();
                    }
                }
                if bonus > 0 {
                    for u in &mut self.units {
                        u.a += 2 * bonus;
                        u.h += bonus;
                    }
                }
            }
            *i += 1
        }
    }
    fn play_gems(&mut self, index: usize, count: i32, rng: &mut StdRng) {
        self.units[index].gem(self.g, count);
        let source = self.units[index];
        if source.name != "Geomagus Roogug" || self.units.len() < 2 {
            return;
        }
        // Multiple Roogugs are excluded by unsupported() because copies can chain.
        for _ in 0..count {
            let j = rng.gen_range(0..self.units.len() - 1);
            let target = j + usize::from(j >= index);
            self.units[target].gem(self.g, source.mult());
        }
    }
    fn death(&mut self, i: usize, c: Unit<'a>, rng: &mut StdRng) {
        self.trigger(i, c, false, rng)
    }
    fn trigger(&mut self, mut i: usize, c: Unit<'a>, rally: bool, rng: &mut StdRng) {
        let m = c.mult();
        let times = 1 + self
            .units
            .iter()
            .filter(|u| u.name == "Titus Rivendare")
            .map(|u| u.mult())
            .sum::<i32>();
        let plain = |name: &'static str, a, h| Unit {
            name,
            a,
            h,
            base: a,
            ..Default::default()
        };
        for _ in 0..times {
            match c.name {
                "Auto Assembler" => {
                    let stats = plain(
                        "Ancestral Automaton",
                        (3 + 4 * self.automata) * m,
                        (4 + 2 * self.automata) * m,
                    );
                    self.summon(
                        rng,
                        &mut i,
                        Unit {
                            tier: 2,
                            mech: true,
                            gold: c.gold,
                            ..stats
                        },
                        1,
                    )
                }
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
                        ..plain("Turtle", 2 * m, 3 * m)
                    },
                    1,
                ),
                "Sneed's New Shredder" => {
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
                "Cord Puller" => self.summon(
                    rng,
                    &mut i,
                    Unit {
                        mech: true,
                        ..plain("Microbot", m, m)
                    },
                    1,
                ),
                "Underrot Spawn" => {
                    self.summon(rng, &mut i, plain("Tentacle", 1, 1), m);
                    for u in &mut self.units {
                        u.a += m
                    }
                }
                "Underrot Infestor" => {
                    self.summon(rng, &mut i, plain("Tentacle", c.a + 1, 1), 2 * m)
                }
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
                        if let Some(u) = self.units.get(j)
                            && u.name == "Moon-Bacon Jazzer"
                        {
                            self.g.1 += m * u.mult();
                        }
                    }
                }
                "Prickly Piper" => self.g.0 += m,
                "Timewarped Jazzer" => self.g.1 += 3 * m,
                "Sanguine Champion" => {
                    self.g.0 += m;
                    self.g.1 += m
                }
                "Three Lil' Quilboar" => {
                    for k in 0..self.units.len() {
                        if self.units[k].boar {
                            self.play_gems(k, 3 * m, rng)
                        }
                    }
                }
                "Scarlet Skull" | "Mummifier" => {
                    let mut eligible: Vec<_> = self.units.iter_mut().filter(|u| u.undead).collect();
                    for _ in 0..m {
                        if eligible.is_empty() {
                            break;
                        }
                        let u = eligible.swap_remove(rng.gen_range(0..eligible.len()));
                        if c.name == "Scarlet Skull" {
                            u.a += m;
                            u.h += 2 * m;
                            break;
                        } else {
                            u.reborn = true
                        }
                    }
                }
                _ => {}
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
        }
        if c.reborn {
            let k = c.printed;
            self.summon(
                rng,
                &mut i,
                Unit {
                    a: c.base,
                    h: 1,
                    reborn: false,
                    rituals: 0,
                    piper_hits: 0,
                    taunt: k & 1 != 0,
                    shield: k & 2 != 0,
                    wind: k & 4 != 0,
                    venom: k & 8 != 0,
                    poison: k & 16 != 0,
                    ..c
                },
                1,
            )
        }
    }
    fn after_hit(&mut self, i: usize, shield: bool, health: i32) {
        let hit = &mut self.units[i];
        if hit.h < health && hit.name == "Timewarped Piper" && hit.piper_hits < 3 {
            self.g.0 += hit.mult();
            hit.piper_hits += 1;
        }
        if !shield || hit.shield {
            return;
        }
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
    }
    fn attack(&mut self, other: &mut Side<'a>, rng: &mut StdRng) {
        let len = self.units.len();
        let Some(i) = (0..len)
            .map(|offset| (self.cursor + offset) % len)
            .find(|&i| self.units[i].a > 0)
        else {
            return;
        };
        self.cursor = i;
        for _ in 0..if self.units[i].wind { 2 } else { 1 } {
            if self.units[self.cursor].name == "Monstrous Macaw" {
                for _ in 0..self.units[self.cursor].mult() {
                    if let Some(j) = self.units.iter().position(|u| {
                        u.name != "Monstrous Macaw" && (scripted_death(u.name) || u.rituals > 0)
                    }) {
                        let mut trigger = self.units[j];
                        trigger.reborn = false;
                        // A Rally trigger keeps the original attacker in play, even when
                        // a summon lands precisely at the attacker's old index.
                        let (attacker, before) = (self.cursor, self.units.len());
                        self.trigger(j + 1, trigger, true, rng);
                        if j < attacker {
                            self.cursor = attacker + self.units.len() - before;
                        }
                    }
                }
            }
            let i = self.cursor;
            let n = other.units.iter().filter(|u| u.taunt).count();
            let j = if n > 0 {
                other
                    .units
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| u.taunt)
                    .nth(rng.gen_range(0..n))
                    .unwrap()
                    .0
            } else {
                rng.gen_range(0..other.units.len())
            };
            let m = self.units[i].mult();
            let name = self.units[i].name;
            match name {
                "Sin'dorei Straight Shot" => {
                    other.units[j].taunt = false;
                    other.units[j].reborn = false
                }
                "Sanguine Refiner" => {
                    self.g.0 += m;
                    self.g.1 += m
                }
                "Tusked Camper" => self.units[i].gem(self.g, m),
                "Razorfen Vineweaver" => self.units[i].gem(self.g, 4 * m),
                "Bonker" | "Timewarped Bonker" => {
                    for k in 0..self.units.len() {
                        if k == i {
                            continue;
                        }
                        self.play_gems(k, if name == "Bonker" { m } else { 2 * m }, rng)
                    }
                }
                _ => {}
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
            a.hit(d);
            d.hit(a);
            if a.h <= 0 && a.name == "Leeroy the Reckless" {
                d.h = 0
            }
            if d.h <= 0 && d.name == "Leeroy the Reckless" {
                a.h = 0
            }
            let killed = d.h <= 0;
            let spill = if name == "Wildfire Elemental" && killed && !before_d.0 {
                (a.a - before_d.1).max(0)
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
            self.after_hit(i, before_a.0, before_a.1);
            other.after_hit(j, before_d.0, before_d.1);
            for (k, shield, hp) in splash {
                other.after_hit(k, shield, hp);
            }
            if dead {
                let c = self.units.remove(i);
                self.casualty(i, c, rng)
            }
            if cleave || spill > 0 {
                // Remove simultaneous casualties before resolving their summons.
                let mut fallen = vec![];
                for k in (j.saturating_sub(1)..=(j + 1).min(other.units.len() - 1)).rev() {
                    if other.units[k].h <= 0 {
                        if k < other.cursor {
                            other.cursor -= 1;
                        }
                        fallen.push((k, other.units.remove(k)));
                    }
                }
                let mut offset = 0;
                for (removed, (k, c)) in fallen.into_iter().rev().enumerate() {
                    let before = other.units.len();
                    other.casualty(k - removed + offset, c, rng);
                    offset += other.units.len() - before;
                }
            } else if killed {
                let c = other.units.remove(j);
                if j < other.cursor {
                    other.cursor -= 1
                }
                other.casualty(j, c, rng)
            }
            if dead {
                return;
            }
            if other.units.is_empty() {
                break;
            }
        }
        self.cursor += 1;
    }
}
fn scripted_death(name: &str) -> bool {
    matches!(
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
            | "Underrot Spawn"
            | "Underrot Infestor"
            | "Plaguerunner"
            | "Goldrinn, the Great Wolf"
            | "Timewarped Rylak"
            | "Wintergrasp Ghoul"
            | "Prickly Piper"
            | "Timewarped Jazzer"
            | "Sanguine Champion"
            | "Three Lil' Quilboar"
            | "Scarlet Skull"
            | "Mummifier"
    )
}
fn unsupported_hand(hand: &[Card]) -> bool {
    unsupported(hand).next().is_some()
}
pub fn unsupported(cards: &[Card]) -> impl Iterator<Item = &str> {
    // A casualty can expose a different neighbor. Restrict the whole board
    // to known non-Battlecries and the one Battlecry simulated here.
    let unknown_rylak = cards.iter().any(|c| {
        !matches!(
            c.name.as_str(),
            "Timewarped Rylak"
                | "Moon-Bacon Jazzer"
                | "Prickly Piper"
                | "Monstrous Macaw"
                | "Imp-erial"
                | "Titus Rivendare"
        )
    });
    let multiple_roogugs = cards.iter().filter(|c| c.name == "Geomagus Roogug").count() > 1;
    let unknown_trigger = cards
        .iter()
        .any(|c| c.deathrattle && !scripted_death(&c.name));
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
            "Monstrous Macaw" => unknown_trigger,
            "Geomagus Roogug" => multiple_roogugs,
            "Auto Assembler" => c.automaton_count.is_none(),
            "Boom-in-a-Box" | "Mantid Queen" | "Choral Mrrrglr" | "Costume Enthusiast"
            | "Sandy" => !c.after_opening,
            "Timewarped Rylak" => unknown_rylak,
            "Obsidian Ravager"
            | "Jailbird Juggernaut"
            | "Deathly Striker"
            | "Stitched Salvager"
            | "Kangor's Apprentice"
            | "Ghastcoiler"
            | "The Last One Standing"
            | "Land Upheaver"
            | "C'Thrax Wrecker"
            | "Heroic Underdog" => true,
            _ => false,
        })
        .map(|c| c.name.as_str())
}
/// Overflow buffs from additional summons are not reconstructible from the board alone.
pub fn wave_blockers(s: &crate::log::Seen) -> impl Iterator<Item = &str> {
    let whelps = s.hero.split_whitespace().last() == Some("Onyxia");
    let issue = if whelps && s.whelp.is_none() {
        Some("Onyxia · unknown Whelp stats")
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
    unsupported(&s.board).chain(issue)
}
pub fn omitted<'a>(a: &'a [Card], b: &'a [Card]) -> Option<&'a str> {
    unsupported(a).chain(unsupported(b)).next()
}

fn fight<'a>(us: &mut Side<'a>, them: &mut Side<'a>, rng: &mut StdRng) {
    let mut first = if us.units.len() == them.units.len() {
        rng.gen_bool(0.5)
    } else {
        us.units.len() > them.units.len()
    };
    for _ in 0..150 {
        if us.units.is_empty() || them.units.is_empty() {
            break;
        }
        if us.pending {
            us.immediate(them, rng);
            continue;
        }
        if them.pending {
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
        let mut rng = StdRng::seed_from_u64(samples as u64 * 1000 + i as u64);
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
        ]
    };
    let sum = |a: [i32; 4], b: [i32; 4]| std::array::from_fn(|i| a[i] + b[i]);
    let mut n = samples.min(160);
    let mut totals = (0..n).map(trial).fold([0; 4], sum);
    if samples > n && (samples < 640 || totals[0].max(totals[1]) < 158) {
        let extra = if samples >= 320 {
            (n..samples)
                .into_par_iter()
                .with_min_len(96)
                .map(trial)
                .reduce(|| [0; 4], sum)
        } else {
            (n..samples).map(trial).fold([0; 4], sum)
        };
        totals = sum(totals, extra);
        n = samples;
    }
    let pct = |x: i32| (x * 100 + n / 2) / n;
    let w = pct(totals[0]);
    let l = pct(totals[1]).min(100 - w);
    Estimate {
        odds: [w, 100 - w - l, l],
        damage: totals[2] as f64 / n as f64,
        lethal: pct(totals[3]),
        samples: n,
    }
}
pub fn odds(a: &[Card], b: &[Card], cat: &Catalog, g: (Gems, Gems), samples: i32) -> [i32; 3] {
    wave_odds(a, b, cat, g, samples, (None, None))
}
pub(crate) fn wave_odds(
    a: &[Card],
    b: &[Card],
    cat: &Catalog,
    g: (Gems, Gems),
    samples: i32,
    whelps: (Option<i32>, Option<i32>),
) -> [i32; 3] {
    let mut base = Side::new(a, cat, g.0);
    let mut rival = Side::new(b, cat, g.1);
    base.whelp = whelps.0;
    rival.whelp = whelps.1;
    trials(samples, 0, 0, |rng, _| {
        let (mut us, mut them) = (base.clone(), rival.clone());
        us.start(rng);
        fight(&mut us, &mut them, rng);
        (!us.units.is_empty(), !them.units.is_empty(), 0)
    })
    .odds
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
    let us = Side::new(&s.board, cat, s.gems);
    let them = Side::from_seen(enemy, cat);
    trials(samples, s.hp(), s.damage_cap, |rng, _| {
        let (mut a, mut b) = (us.clone(), them.clone());
        a.start(rng);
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
    if boards
        .iter()
        .any(|s| s.board.is_empty() || wave_blockers(s).next().is_some())
    {
        return None;
    }
    let sides = boards.map(|s| Side::from_seen(s, cat));
    Some(trials(samples, hp, cap, |rng, i| {
        let [mut us, mut ally, mut them, mut enemy] = sides.clone();
        if !known_order {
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
            fight(&mut us, &mut them, rng);
            if !us.units.is_empty() && !them.units.is_empty() {
                return (true, true, 0);
            }
        }
        (
            !us.units.is_empty() || !ally.units.is_empty(),
            !them.units.is_empty() || !enemy.units.is_empty(),
            boards[2].tier.max(boards[3].tier) + them.stars() + enemy.stars(),
        )
    }))
}
pub fn cleaves(name: &str) -> bool {
    matches!(name, "Blade Collector" | "Cave Hydra" | "Foe Reaper 4000")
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
pub fn placement(a: &[Card], b: &[Card], cat: &Catalog, g: (Gems, Gems)) -> Option<Placement> {
    if b.is_empty() || omitted(a, b).is_some() {
        return None;
    }
    search_order(a, cat, "1v1", b.iter().any(splash_attacker), |cards, n| {
        Some(odds(cards, b, cat, g, n))
    })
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
            ["Turtle", "Skeleton", "Skeleton"]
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
        assert!(omitted(&[cards[0].clone(), cards[0].clone()], &[]).is_some());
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
        assert!(!side.pending);
        side.casualty(0, Unit::default(), &mut rng);
        assert!(side.pending);
        assert_eq!(side.units[1].h, 3);
        side.immediate(&mut other, &mut rng);
        assert_eq!(other.units[0].h, 17);
        assert_eq!(side.cursor, 0);
        assert!(!side.pending);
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
        assert!(!a.pending);
        a.units.clear();
        a.deaths = 7;
        a.casualty(0, Unit::default(), &mut rng);
        assert_eq!(a.units.len(), 1);
        assert!(a.pending);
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
            ["Sewer Rat", "Turtle", "Monstrous Macaw", "Manasaber"]
        );
        assert!(team.units[0].reborn);
        assert_eq!(team.units[2].h, 2);
        assert_eq!(team.units[team.cursor].name, "Manasaber");
    }
}
